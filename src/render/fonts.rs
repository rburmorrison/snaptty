use std::path::Path;
use std::sync::Arc;

use anyhow::Context as _;
use resvg::usvg::fontdb;

use crate::terminal::TerminalDocument;

use super::types::SvgFontStack;

const BUNDLED_JETBRAINS_REGULAR: &[u8] =
    include_bytes!("../../resources/fonts/JetBrainsMono-Regular.ttf");
const BUNDLED_JETBRAINS_BOLD: &[u8] =
    include_bytes!("../../resources/fonts/JetBrainsMono-Bold.ttf");
const BUNDLED_JETBRAINS_ITALIC: &[u8] =
    include_bytes!("../../resources/fonts/JetBrainsMono-Italic.ttf");
const BUNDLED_JETBRAINS_BOLD_ITALIC: &[u8] =
    include_bytes!("../../resources/fonts/JetBrainsMono-BoldItalic.ttf");
const BUNDLED_NERD_SYMBOLS: &[u8] =
    include_bytes!("../../resources/fonts/SymbolsNerdFontMono-Regular.ttf");

const DEFAULT_PRIMARY_FAMILY: &str = "JetBrains Mono";

#[derive(Debug, Clone)]
struct SharedFontBytes(Arc<Vec<u8>>);

impl AsRef<[u8]> for SharedFontBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug, Clone)]
enum PreparedFontSource {
    Bundled {
        custom_file_bytes: Option<SharedFontBytes>,
    },
    PreloadedSystemDatabase(Arc<fontdb::Database>),
}

/// Validated font selection ready for SVG emission and deferred PNG font-database loading.
#[derive(Debug, Clone)]
pub struct PreparedFont {
    source: PreparedFontSource,
    font_stack: SvgFontStack,
}

impl PreparedFont {
    /// Ordered SVG `font-family` stack starting with the resolved primary font family.
    #[must_use]
    pub const fn font_stack(&self) -> &SvgFontStack {
        &self.font_stack
    }

    /// Materializes the `fontdb::Database` for PNG rasterization, scanning system fonts only when
    /// `load_system_fallback` is `true` (or already scanned for a custom system family).
    #[must_use]
    pub fn into_loaded_fonts(self, load_system_fallback: bool) -> LoadedFonts {
        match self.source {
            PreparedFontSource::Bundled { custom_file_bytes } => {
                let mut database = fontdb::Database::new();
                load_bundled_faces(&mut database);

                if let Some(bytes) = custom_file_bytes {
                    database.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
                }

                if load_system_fallback {
                    database.load_system_fonts();
                }

                database.set_monospace_family(self.font_stack.primary_family());

                LoadedFonts {
                    database: Arc::new(database),
                    font_stack: self.font_stack,
                }
            }
            PreparedFontSource::PreloadedSystemDatabase(database) => LoadedFonts {
                database,
                font_stack: self.font_stack,
            },
        }
    }
}

/// Populated font database and matching SVG `font-family` stack ready for PNG rasterization and
/// SVG emission.
#[derive(Debug, Clone)]
pub struct LoadedFonts {
    /// Font database containing bundled faces and optional system fallback fonts.
    pub database: Arc<fontdb::Database>,
    /// Ordered SVG `font-family` stack starting with the resolved primary font family.
    pub font_stack: SvgFontStack,
}

/// Validates `requested_font` fail-fast without eagerly scanning system fonts for bundled defaults
/// or custom font files.
///
/// # Errors
///
/// Returns an error if `requested_font` is empty, an explicit font file path cannot be read or
/// parsed, or a requested custom font family name is not installed on the system.
pub fn prepare_font(requested_font: &str) -> anyhow::Result<PreparedFont> {
    let trimmed = requested_font.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Font setting cannot be empty");
    }

    if trimmed.eq_ignore_ascii_case(DEFAULT_PRIMARY_FAMILY) {
        return Ok(PreparedFont {
            source: PreparedFontSource::Bundled {
                custom_file_bytes: None,
            },
            font_stack: SvgFontStack::new(DEFAULT_PRIMARY_FAMILY),
        });
    }

    let path_candidate = Path::new(trimmed);
    if looks_like_font_path(path_candidate) {
        let (primary_family, bytes) = read_custom_font_file(path_candidate)?;
        return Ok(PreparedFont {
            source: PreparedFontSource::Bundled {
                custom_file_bytes: Some(bytes),
            },
            font_stack: SvgFontStack::new(primary_family),
        });
    }

    let mut database = fontdb::Database::new();
    load_bundled_faces(&mut database);
    database.load_system_fonts();

    let matched_family = find_matching_family_name(&database, trimmed).with_context(|| {
        format!(
            "Font `{trimmed}` was not found in bundled or system fonts (pass a `.ttf`/`.otf` path or an installed family name)"
        )
    })?;
    database.set_monospace_family(&matched_family);

    Ok(PreparedFont {
        source: PreparedFontSource::PreloadedSystemDatabase(Arc::new(database)),
        font_stack: SvgFontStack::new(matched_family),
    })
}

/// Loads bundled `JetBrains Mono` and `Symbols Nerd Font Mono` fonts together with any requested
/// custom font path or system font family.
///
/// # Errors
///
/// Returns an error if an explicit font file path cannot be read or parsed, or if a requested
/// custom font family name is not installed on the system.
pub fn load_font_database(requested_font: &str) -> anyhow::Result<LoadedFonts> {
    prepare_font(requested_font).map(|prepared| prepared.into_loaded_fonts(true))
}

/// Returns `true` if `document` contains glyphs outside the bundled `JetBrains Mono` and
/// `Symbols Nerd Font Mono` coverage and therefore benefits from scanning system fallback fonts.
#[must_use]
pub fn document_needs_system_font_fallback(document: &TerminalDocument) -> bool {
    if document
        .title
        .as_deref()
        .is_some_and(text_needs_system_font_fallback)
    {
        return true;
    }

    if document
        .truncation_footer_text()
        .as_deref()
        .is_some_and(text_needs_system_font_fallback)
    {
        return true;
    }

    document
        .prompt_rows
        .iter()
        .chain(document.output_rows.iter())
        .flat_map(|row| row.cells.iter())
        .any(|cell| text_needs_system_font_fallback(&cell.text))
}

fn text_needs_system_font_fallback(text: &str) -> bool {
    text.chars().any(char_needs_system_font_fallback)
}

const fn char_needs_system_font_fallback(ch: char) -> bool {
    !(ch.is_ascii()
        || ch == '…'
        || matches!(ch, '\u{2500}'..='\u{259F}')
        || matches!(ch, '\u{E000}'..='\u{F8FF}'))
}

fn load_bundled_faces(database: &mut fontdb::Database) {
    database.load_font_data(BUNDLED_JETBRAINS_REGULAR.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_BOLD.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_ITALIC.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_BOLD_ITALIC.to_vec());
    database.load_font_data(BUNDLED_NERD_SYMBOLS.to_vec());
}

fn looks_like_font_path(path: &Path) -> bool {
    if path.exists() || path.components().count() > 1 {
        return true;
    }

    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("ttf")
                || ext.eq_ignore_ascii_case("otf")
                || ext.eq_ignore_ascii_case("ttc")
                || ext.eq_ignore_ascii_case("otc")
        })
}

fn read_custom_font_file(path: &Path) -> anyhow::Result<(String, SharedFontBytes)> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read font file `{}`", path.display()))?;
    let shared_bytes = SharedFontBytes(Arc::new(bytes));

    let mut probe = fontdb::Database::new();
    let loaded_ids = probe.load_font_source(fontdb::Source::Binary(Arc::new(shared_bytes.clone())));

    let Some(first_id) = loaded_ids.first().copied() else {
        anyhow::bail!(
            "Font file `{}` did not contain any valid font faces",
            path.display()
        );
    };

    let family_name = probe
        .face(first_id)
        .and_then(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .with_context(|| {
            format!(
                "Font file `{}` is missing a font family name",
                path.display()
            )
        })?;

    Ok((family_name, shared_bytes))
}

fn find_matching_family_name(database: &fontdb::Database, requested: &str) -> Option<String> {
    for face in database.faces() {
        for (family, _) in &face.families {
            if family.eq_ignore_ascii_case(requested) {
                return Some(family.clone());
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use resvg::usvg::fontdb;

    use crate::render::types::NERD_FONT_SYMBOLS_FAMILY;

    use super::{DEFAULT_PRIMARY_FAMILY, load_font_database};

    #[test]
    fn loads_bundled_jetbrains_mono_faces_and_nerd_symbols() {
        let loaded = load_font_database(DEFAULT_PRIMARY_FAMILY).expect("bundled fonts load");
        assert_eq!(loaded.font_stack.primary_family(), "JetBrains Mono");

        let css_stack = loaded.font_stack.to_css_font_family();
        assert!(
            css_stack.contains(NERD_FONT_SYMBOLS_FAMILY),
            "expected Nerd Font fallback `{NERD_FONT_SYMBOLS_FAMILY}` in `{css_stack}`"
        );

        let regular = loaded.database.query(&fontdb::Query {
            families: &[fontdb::Family::Name("JetBrains Mono")],
            weight: fontdb::Weight::NORMAL,
            style: fontdb::Style::Normal,
            ..fontdb::Query::default()
        });
        let bold = loaded.database.query(&fontdb::Query {
            families: &[fontdb::Family::Name("JetBrains Mono")],
            weight: fontdb::Weight::BOLD,
            style: fontdb::Style::Normal,
            ..fontdb::Query::default()
        });
        let italic = loaded.database.query(&fontdb::Query {
            families: &[fontdb::Family::Name("JetBrains Mono")],
            weight: fontdb::Weight::NORMAL,
            style: fontdb::Style::Italic,
            ..fontdb::Query::default()
        });
        let nerd = loaded.database.query(&fontdb::Query {
            families: &[fontdb::Family::Name(NERD_FONT_SYMBOLS_FAMILY)],
            ..fontdb::Query::default()
        });

        assert!(regular.is_some());
        assert!(bold.is_some());
        assert!(italic.is_some());
        assert!(nerd.is_some());
    }

    #[test]
    fn errors_clearly_on_missing_font_path_or_unknown_family() {
        let missing_path =
            load_font_database("/nonexistent/path/to/MyFont.ttf").expect_err("missing file fails");
        assert!(
            missing_path
                .to_string()
                .contains("Failed to read font file"),
            "unexpected error: {missing_path:#}"
        );

        let missing_family = load_font_database("SnapttyDefinitelyMissingFont12345")
            .expect_err("unknown family fails");
        assert!(
            missing_family
                .to_string()
                .contains("was not found in bundled or system fonts"),
            "unexpected error: {missing_family:#}"
        );
    }

    #[test]
    fn bundled_nerd_font_declares_expected_family_constant() {
        let mut database = fontdb::Database::new();
        database.load_font_data(super::BUNDLED_NERD_SYMBOLS.to_vec());
        assert!(
            super::find_matching_family_name(
                &database,
                crate::render::types::NERD_FONT_SYMBOLS_FAMILY
            )
            .is_some(),
            "bundled Nerd Font TTF must declare `{}`",
            crate::render::types::NERD_FONT_SYMBOLS_FAMILY
        );
    }

    #[test]
    fn prepared_default_font_skips_system_scan_when_fallback_is_unneeded() {
        let prepared = super::prepare_font(DEFAULT_PRIMARY_FAMILY).expect("prepares cleanly");
        assert_eq!(
            prepared.font_stack().primary_family(),
            DEFAULT_PRIMARY_FAMILY
        );

        let bundled_only = prepared.into_loaded_fonts(false);
        assert_eq!(bundled_only.database.len(), 5);
    }

    #[test]
    fn detects_when_document_needs_system_font_fallback() {
        use crate::terminal::{CellStyle, PositionedCell, TerminalDocument, TerminalRow};

        let covered_doc = TerminalDocument {
            columns: 10,
            prompt_rows: Vec::new(),
            output_rows: vec![TerminalRow {
                cells: vec![
                    PositionedCell {
                        column: 0,
                        width_columns: 1,
                        text: String::from("─"),
                        style: CellStyle::default(),
                    },
                    PositionedCell {
                        column: 1,
                        width_columns: 1,
                        text: String::from("\u{e0b0}"),
                        style: CellStyle::default(),
                    },
                    PositionedCell {
                        column: 2,
                        width_columns: 1,
                        text: String::from("a"),
                        style: CellStyle::default(),
                    },
                ],
            }],
            truncated_row_count: 3,
            title: Some(String::from("bat Cargo.toml")),
        };
        assert!(!super::document_needs_system_font_fallback(&covered_doc));

        let cjk_doc = TerminalDocument {
            output_rows: vec![TerminalRow {
                cells: vec![PositionedCell {
                    column: 0,
                    width_columns: 2,
                    text: String::from("界"),
                    style: CellStyle::default(),
                }],
            }],
            ..covered_doc
        };
        assert!(super::document_needs_system_font_fallback(&cjk_doc));
    }
}
