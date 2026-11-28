use std::path::Path;
use std::sync::Arc;

use anyhow::Context as _;
use resvg::usvg::fontdb;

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

/// Populated font database and matching SVG `font-family` stack ready for PNG rasterization and
/// SVG emission.
#[derive(Debug, Clone)]
pub struct LoadedFonts {
    /// Font database containing bundled faces and system fallback fonts.
    pub database: Arc<fontdb::Database>,
    /// Ordered SVG `font-family` stack starting with the resolved primary font family.
    pub font_stack: SvgFontStack,
}

/// Loads bundled `JetBrains Mono` and `Symbols Nerd Font Mono` fonts together with any requested
/// custom font path or system font family.
///
/// # Errors
///
/// Returns an error if an explicit font file path cannot be read or parsed, or if a requested
/// custom font family name is not installed on the system.
pub fn load_font_database(requested_font: &str) -> anyhow::Result<LoadedFonts> {
    let trimmed = requested_font.trim();
    if trimmed.is_empty() {
        anyhow::bail!("Font setting cannot be empty");
    }

    let mut database = fontdb::Database::new();
    load_bundled_faces(&mut database);

    let nerd_fallback_family = detect_bundled_family(&database, BUNDLED_NERD_SYMBOLS)
        .unwrap_or_else(|| String::from(super::types::NERD_FONT_SYMBOLS_FAMILY));

    if trimmed.eq_ignore_ascii_case(DEFAULT_PRIMARY_FAMILY) {
        database.load_system_fonts();
        database.set_monospace_family(DEFAULT_PRIMARY_FAMILY);

        return Ok(LoadedFonts {
            database: Arc::new(database),
            font_stack: SvgFontStack::with_fallback(DEFAULT_PRIMARY_FAMILY, nerd_fallback_family),
        });
    }

    let path_candidate = Path::new(trimmed);
    if looks_like_font_path(path_candidate) {
        let primary_family = load_custom_font_file(&mut database, path_candidate)?;
        database.load_system_fonts();
        database.set_monospace_family(&primary_family);

        return Ok(LoadedFonts {
            database: Arc::new(database),
            font_stack: SvgFontStack::with_fallback(primary_family, nerd_fallback_family),
        });
    }

    database.load_system_fonts();
    let matched_family = find_matching_family_name(&database, trimmed).with_context(|| {
        format!(
            "Font `{trimmed}` was not found in bundled or system fonts (pass a `.ttf`/`.otf` path or an installed family name)"
        )
    })?;
    database.set_monospace_family(&matched_family);

    Ok(LoadedFonts {
        database: Arc::new(database),
        font_stack: SvgFontStack::with_fallback(matched_family, nerd_fallback_family),
    })
}

fn load_bundled_faces(database: &mut fontdb::Database) {
    database.load_font_data(BUNDLED_JETBRAINS_REGULAR.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_BOLD.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_ITALIC.to_vec());
    database.load_font_data(BUNDLED_JETBRAINS_BOLD_ITALIC.to_vec());
    database.load_font_data(BUNDLED_NERD_SYMBOLS.to_vec());
}

fn detect_bundled_family(database: &fontdb::Database, bytes: &[u8]) -> Option<String> {
    let mut probe = fontdb::Database::new();
    let ids = probe.load_font_source(fontdb::Source::Binary(Arc::new(bytes.to_vec())));
    let first_id = ids.first().copied()?;
    let family = probe
        .face(first_id)?
        .families
        .first()
        .map(|(name, _)| name.clone())?;

    find_matching_family_name(database, &family).or(Some(family))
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

fn load_custom_font_file(database: &mut fontdb::Database, path: &Path) -> anyhow::Result<String> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read font file `{}`", path.display()))?;
    let loaded_ids = database.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));

    let Some(first_id) = loaded_ids.first().copied() else {
        anyhow::bail!(
            "Font file `{}` did not contain any valid font faces",
            path.display()
        );
    };

    let family_name = database
        .face(first_id)
        .and_then(|face| face.families.first())
        .map(|(name, _)| name.clone())
        .with_context(|| {
            format!(
                "Font file `{}` is missing a font family name",
                path.display()
            )
        })?;

    Ok(family_name)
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
}
