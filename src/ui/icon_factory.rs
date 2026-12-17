use fltk::enums::ColorDepth;
use fltk::image::{RgbImage, SvgImage};

pub fn create_topbar_image(parent_width: i32, icon_size: i32) -> RgbImage {
    const BACKGROUND_RGBA: [u8; 4] = [60, 60, 60, 170];

    let w: i32 = parent_width - icon_size - icon_size;
    let h: i32 = icon_size;

    #[allow(clippy::cast_sign_loss)]
    let pixel_count: usize = (w * h) as usize;

    let buffer: Vec<u8> = BACKGROUND_RGBA.repeat(pixel_count);
    RgbImage::new(&buffer, w, h, ColorDepth::Rgba8).unwrap()
}

const MINIMIZE_SVG: &str = r#"<svg viewBox="0 0 32 32"><line x1="3" y1="29" x2="29" y2="29" stroke="rgb(170, 170, 170)" stroke-width="3" stroke-linecap="round"/></svg>"#;

pub fn create_minimize_icon() -> SvgImage {
    SvgImage::from_data(MINIMIZE_SVG).unwrap()
}
