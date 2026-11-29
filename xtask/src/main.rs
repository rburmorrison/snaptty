mod license;
mod notices;
mod sync;

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use clap::{Parser, Subcommand};

use crate::notices::render_third_party_themes_markdown;
use crate::sync::sync_kitty_themes_archive;

#[derive(Parser, Debug)]
#[command(name = "xtask", about = "Repository maintenance tools for snaptty")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Filter a kovidgoyal/kitty-themes ZIP archive and generate bundled archive + notices.
    SyncKittyThemes {
        /// Path to a downloaded kovidgoyal/kitty-themes ZIP archive.
        #[arg(long, value_name = "ZIP_PATH")]
        archive: PathBuf,
        /// Pinned upstream commit SHA recorded in `THIRD_PARTY_THEMES.md`.
        #[arg(long, value_name = "SHA")]
        commit: Option<String>,
        /// Output path for the deterministic bundled ZIP archive.
        #[arg(
            long,
            value_name = "PATH",
            default_value = "resources/themes/kitty-themes.zip"
        )]
        output_zip: PathBuf,
        /// Output path for the generated theme attribution and license notices document.
        #[arg(long, value_name = "PATH", default_value = "THIRD_PARTY_THEMES.md")]
        output_notices: PathBuf,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::SyncKittyThemes {
            archive,
            commit,
            output_zip,
            output_notices,
        } => run_sync_kitty_themes(&archive, commit.as_deref(), &output_zip, &output_notices),
    }
}

fn run_sync_kitty_themes(
    archive_path: &Path,
    commit: Option<&str>,
    output_zip: &Path,
    output_notices: &Path,
) -> anyhow::Result<()> {
    let archive_file = File::open(archive_path).with_context(|| {
        format!(
            "Failed to open upstream archive `{}`",
            archive_path.display()
        )
    })?;
    let report = sync_kitty_themes_archive(archive_file)?;
    let markdown = render_third_party_themes_markdown(&report, commit);

    if let Some(parent) = output_zip
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create `{}`", parent.display()))?;
    }
    fs::write(output_zip, &report.output_zip_bytes)
        .with_context(|| format!("Failed to write `{}`", output_zip.display()))?;

    if let Some(parent) = output_notices
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create `{}`", parent.display()))?;
    }
    fs::write(output_notices, markdown.as_bytes())
        .with_context(|| format!("Failed to write `{}`", output_notices.display()))?;

    print_audit_summary(&report, output_zip, output_notices);
    Ok(())
}

fn print_audit_summary(report: &sync::SyncReport, output_zip: &Path, output_notices: &Path) {
    println!(
        "Synced {} of {} upstream themes -> {} ({} bytes) and {}",
        report.included.len(),
        report.total_upstream,
        output_zip.display(),
        report.output_zip_bytes.len(),
        output_notices.display(),
    );

    if !report.skipped_by_license.is_empty() {
        let skipped_count: usize = report.skipped_by_license.values().map(Vec::len).sum();
        println!("Skipped by license policy ({skipped_count}):");
        for (reason, names) in &report.skipped_by_license {
            println!("  {:>3}  {reason}", names.len());
        }
    }

    if !report.skipped_by_parser.is_empty() {
        println!("Skipped by parser ({}):", report.skipped_by_parser.len());
        for entry in &report.skipped_by_parser {
            println!("  {} ({}): {}", entry.name, entry.file, entry.error);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write as _};

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;
    use crate::license::{ApprovedLicense, LicenseDecision, classify_license};

    #[test]
    fn license_classifier_enforces_strict_agpl3_allowlist() {
        for (approved, expected) in [
            ("MIT", ApprovedLicense::Mit),
            ("The MIT License", ApprovedLicense::Mit),
            ("BSD-2-Clause", ApprovedLicense::Bsd2Clause),
            ("BSD 2-Clause", ApprovedLicense::Bsd2Clause),
            ("BSD-3-Clause", ApprovedLicense::Bsd3Clause),
            ("The BSD 3-Clause License", ApprovedLicense::Bsd3Clause),
            ("ISC", ApprovedLicense::Isc),
            ("GPLv3", ApprovedLicense::Gpl3Only),
            ("GPL-3.0-or-later", ApprovedLicense::Gpl3OrLater),
            ("GPL-2.0-or-later", ApprovedLicense::Gpl2OrLater),
            ("AGPL-3.0", ApprovedLicense::Agpl3Only),
            ("AGPL-3.0-or-later", ApprovedLicense::Agpl3OrLater),
            ("Apache 2.0", ApprovedLicense::Apache2),
            ("Unlicense", ApprovedLicense::Unlicense),
            ("CC0-1.0", ApprovedLicense::Cc0),
            ("0BSD", ApprovedLicense::ZeroBsd),
            ("WTFPL", ApprovedLicense::Wtfpl),
            ("Zlib", ApprovedLicense::Zlib),
            ("MPL-2.0", ApprovedLicense::Mpl2),
        ] {
            assert_eq!(
                classify_license(Some(approved)),
                LicenseDecision::Approved(expected),
                "expected `{approved}` to be approved"
            );
        }

        for rejected in [
            None,
            Some(""),
            Some("   "),
            Some("Unknown"),
            Some("GPL"),
            Some("BSD"),
            Some("GPL-2.0"),
            Some("GPL-2.0-only"),
            Some("CC-BY-SA-4.0"),
            Some("CC-BY-NC-4.0"),
        ] {
            assert!(
                matches!(classify_license(rejected), LicenseDecision::Rejected(_)),
                "expected `{rejected:?}` to be rejected"
            );
        }
    }

    #[test]
    fn sync_produces_deterministic_zip_and_scoped_notices() {
        let mut upstream_bytes = Vec::new();
        {
            let mut writer = ZipWriter::new(Cursor::new(&mut upstream_bytes));
            let options = SimpleFileOptions::default();

            writer
                .start_file("kitty-themes-deadbeef/themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(
                    br#"[
                        {"name": "Valid MIT", "file": "themes/valid_mit.conf", "author": "Alice", "license": "MIT", "is_dark": true},
                        {"name": "Valid GPL3", "file": "themes/valid_gpl3.conf", "author": "Bob", "license": "GPL-3.0", "is_dark": false},
                        {"name": "Missing License", "file": "themes/missing_lic.conf", "is_dark": true},
                        {"name": "Bad GPL2", "file": "themes/bad_gpl2.conf", "license": "GPL-2.0", "is_dark": true},
                        {"name": "Broken Conf", "file": "themes/broken.conf", "license": "MIT", "is_dark": true}
                    ]"#,
                )
                .expect("write themes.json");

            writer
                .start_file("kitty-themes-deadbeef/themes/valid_mit.conf", options)
                .expect("start valid_mit");
            writer
                .write_all(b"foreground #ffffff\nbackground #111111\n")
                .expect("write valid_mit");

            writer
                .start_file("kitty-themes-deadbeef/themes/valid_gpl3.conf", options)
                .expect("start valid_gpl3");
            writer
                .write_all(b"foreground #111111\nbackground #fafafa\n")
                .expect("write valid_gpl3");

            writer
                .start_file("kitty-themes-deadbeef/themes/missing_lic.conf", options)
                .expect("start missing_lic");
            writer
                .write_all(b"foreground #ffffff\nbackground #000000\n")
                .expect("write missing_lic");

            writer
                .start_file("kitty-themes-deadbeef/themes/bad_gpl2.conf", options)
                .expect("start bad_gpl2");
            writer
                .write_all(b"foreground #ffffff\nbackground #000000\n")
                .expect("write bad_gpl2");

            writer
                .start_file("kitty-themes-deadbeef/themes/broken.conf", options)
                .expect("start broken");
            writer
                .write_all(b"background not-a-color\n")
                .expect("write broken");

            writer.finish().expect("finish upstream");
        }

        let first =
            sync_kitty_themes_archive(Cursor::new(&upstream_bytes)).expect("first sync succeeds");
        let second =
            sync_kitty_themes_archive(Cursor::new(&upstream_bytes)).expect("second sync succeeds");

        assert_eq!(first.total_upstream, 5);
        assert_eq!(first.included.len(), 2);
        assert_eq!(first.skipped_by_license.len(), 2);
        assert_eq!(first.skipped_by_parser.len(), 1);
        assert_eq!(first.output_zip_bytes, second.output_zip_bytes);

        let markdown = render_third_party_themes_markdown(&first, Some("deadbeef"));
        assert!(markdown.contains("`deadbeef`"));
        assert!(markdown.contains("| Valid MIT |"));
        assert!(markdown.contains("| Valid GPL3 |"));
        assert!(!markdown.contains("Missing License"));
        assert!(!markdown.contains("Bad GPL2"));
        assert!(markdown.contains("### MIT"));
        assert!(markdown.contains("### GNU General Public License v3.0 (GPL-3.0)"));
        assert!(!markdown.contains("### Apache-2.0"));
    }

    #[test]
    fn sync_rejects_header_mismatch_mpl_exhibit_b_and_sanitizes_notices() {
        let mut upstream_bytes = Vec::new();
        {
            let mut writer = ZipWriter::new(Cursor::new(&mut upstream_bytes));
            let options = SimpleFileOptions::default();

            writer
                .start_file("kitty-themes-deadbeef/themes.json", options)
                .expect("start themes.json");
            writer
                .write_all(
                    br#"[
                        {"name": "Valid Apache", "file": "themes/apache.conf", "author": "A|B", "license": "Apache-2.0", "upstream": "none (yet)"},
                        {"name": "NonUrl", "file": "themes/nonurl.conf", "license": "MIT", "upstream": "not a url | <script>"},
                        {"name": "HeaderMismatch", "file": "themes/mismatch.conf", "license": "MIT"},
                        {"name": "MplIncompatible", "file": "themes/mpl_bad.conf", "license": "MPL-2.0"}
                    ]"#,
                )
                .expect("write themes.json");

            writer
                .start_file("kitty-themes-deadbeef/themes/apache.conf", options)
                .expect("start apache");
            writer
                .write_all(b"foreground #ffffff\nbackground #111111\n")
                .expect("write apache");

            writer
                .start_file("kitty-themes-deadbeef/themes/nonurl.conf", options)
                .expect("start nonurl");
            writer
                .write_all(b"foreground #ffffff\nbackground #222222\n")
                .expect("write nonurl");

            writer
                .start_file("kitty-themes-deadbeef/themes/mismatch.conf", options)
                .expect("start mismatch");
            writer
                .write_all(b"## license: GPL-2.0\nforeground #ffffff\nbackground #333333\n")
                .expect("write mismatch");

            writer
                .start_file("kitty-themes-deadbeef/themes/mpl_bad.conf", options)
                .expect("start mpl_bad");
            writer
                .write_all(
                    b"## Incompatible With Secondary Licenses\nforeground #ffffff\nbackground #444444\n",
                )
                .expect("write mpl_bad");

            writer.finish().expect("finish upstream");
        }

        let report = sync_kitty_themes_archive(Cursor::new(&upstream_bytes)).expect("sync runs");
        assert_eq!(report.included.len(), 2);
        assert!(report.skipped_by_license.contains_key("GPL-2.0"));
        assert!(
            report
                .skipped_by_license
                .contains_key("MPL-2.0 (Incompatible With Secondary Licenses)")
        );

        let markdown = render_third_party_themes_markdown(&report, None);
        assert!(
            markdown.contains("| Valid Apache | `themes/apache.conf` | A\\|B | `Apache-2.0` | — |")
        );
        assert!(markdown.contains("not a url \\| <script>"));
        assert!(!markdown.contains("<not a url"));
        assert!(!markdown.contains("<none (yet)>"));
        // Apache-2.0 text should not start with a leading blank line inside the code block.
        assert!(markdown.contains("```text\nApache License"));
    }

    #[test]
    fn sync_rejects_duplicate_paths_non_conf_and_unsafe_upstream_paths() {
        for (label, json_payload) in [
            (
                "unsafe path",
                r#"[{"name": "Evil", "file": "../evil.conf", "license": "MIT"}]"#,
            ),
            (
                "non-conf path",
                r#"[{"name": "Txt", "file": "themes/readme.txt", "license": "MIT"}]"#,
            ),
            (
                "duplicate path",
                r#"[{"name": "One", "file": "themes/dup.conf", "license": "MIT"}, {"name": "Two", "file": "themes/dup.conf", "license": "MIT"}]"#,
            ),
        ] {
            let mut upstream_bytes = Vec::new();
            {
                let mut writer = ZipWriter::new(Cursor::new(&mut upstream_bytes));
                let options = SimpleFileOptions::default();
                writer
                    .start_file("themes.json", options)
                    .expect("start themes.json");
                writer
                    .write_all(json_payload.as_bytes())
                    .expect("write json");
                writer
                    .start_file("themes/dup.conf", options)
                    .expect("start dup");
                writer
                    .write_all(b"foreground #fff\nbackground #000\n")
                    .expect("write dup");
                writer.finish().expect("finish zip");
            }
            assert!(
                sync_kitty_themes_archive(Cursor::new(&upstream_bytes)).is_err(),
                "expected `{label}` to fail"
            );
        }
    }
}
