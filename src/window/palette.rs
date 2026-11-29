use crate::theme::{ColorTheme, LIGHT_LUMINANCE_THRESHOLD, ResolvedWindowMode, RgbColor};

pub(super) const BLACK: RgbColor = RgbColor::new(0x00, 0x00, 0x00);
pub(super) const WHITE: RgbColor = RgbColor::new(0xff, 0xff, 0xff);
pub(super) const WCAG_AA_TEXT_CONTRAST: f64 = 4.5;

pub(super) fn ensure_wcag_aa_contrast(
    candidate: RgbColor,
    background: RgbColor,
    fallback: RgbColor,
) -> RgbColor {
    if candidate.contrast_ratio(background) >= WCAG_AA_TEXT_CONTRAST {
        return candidate;
    }

    if fallback.contrast_ratio(background) >= WCAG_AA_TEXT_CONTRAST {
        return fallback;
    }

    if WHITE.contrast_ratio(background) >= BLACK.contrast_ratio(background) {
        WHITE
    } else {
        BLACK
    }
}

pub(super) fn matching_tab_bar_background(
    color_theme: &ColorTheme,
    mode: ResolvedWindowMode,
) -> Option<RgbColor> {
    color_theme
        .chrome_accents
        .tab_bar_background
        .filter(|color| match mode {
            ResolvedWindowMode::Dark => color.relative_luminance() < LIGHT_LUMINANCE_THRESHOLD,
            ResolvedWindowMode::Light => color.relative_luminance() >= LIGHT_LUMINANCE_THRESHOLD,
        })
}
