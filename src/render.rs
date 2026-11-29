//! Pure SVG builder, bundled font loading, and `resvg` PNG rasterization.

mod box_drawing;
mod color;
mod fonts;
mod outline;
mod raster;
mod shadow;
mod svg;
mod types;

pub use color::{ResolvedCellColors, resolve_cell_colors, resolve_terminal_color};
pub use fonts::{
    LoadedFonts, PreparedFont, document_needs_system_font_fallback, load_font_database,
    prepare_font,
};
pub use outline::outline_svg_text;
pub use raster::{PixelOutput, RasterizedImage, rasterize_image, rasterize_png};
pub use svg::build_svg;
pub use types::{CellMetrics, RenderedSvg, SvgFontStack};
