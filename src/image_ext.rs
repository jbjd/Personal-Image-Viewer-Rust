use std::error;
use std::io::Cursor;
use std::path::Path;

use fltk::enums::ColorDepth;
use image::DynamicImage;

use crate::utils::piv_logger;

pub struct PivImage {
    pub data: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub depth: ColorDepth,
}

impl PivImage {
    pub fn new(data: Vec<u8>, width: i32, height: i32, depth: ColorDepth) -> Self {
        Self {
            data,
            width,
            height,
            depth,
        }
    }

    pub fn from_image(dynamic_image: DynamicImage) -> Self {
        match dynamic_image {
            DynamicImage::ImageLuma8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(i.into_raw(), w as i32, h as i32, ColorDepth::L8)
            }
            DynamicImage::ImageLumaA8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(i.into_raw(), w as i32, h as i32, ColorDepth::La8)
            }
            DynamicImage::ImageRgb8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(i.into_raw(), w as i32, h as i32, ColorDepth::Rgb8)
            }
            DynamicImage::ImageRgba8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(i.into_raw(), w as i32, h as i32, ColorDepth::Rgba8)
            }
            DynamicImage::ImageLuma16(_) => {
                let luma = dynamic_image.to_luma8();
                let (w, h) = luma.dimensions();
                PivImage::new(luma.into_raw(), w as i32, h as i32, ColorDepth::L8)
            }
            DynamicImage::ImageLumaA16(_) => {
                let luma_alpha = dynamic_image.to_luma_alpha8();
                let (w, h) = luma_alpha.dimensions();
                PivImage::new(luma_alpha.into_raw(), w as i32, h as i32, ColorDepth::La8)
            }
            _ => {
                if dynamic_image.has_alpha() {
                    let rgba = dynamic_image.into_rgba8();
                    let (w, h) = rgba.dimensions();
                    PivImage::new(rgba.into_raw(), w as i32, h as i32, ColorDepth::Rgba8)
                } else {
                    let rgb = dynamic_image.into_rgb8();
                    let (w, h) = rgb.dimensions();
                    PivImage::new(rgb.into_raw(), w as i32, h as i32, ColorDepth::Rgb8)
                }
            }
        }
    }
}

pub fn open_image<P: AsRef<Path>>(path: P) -> Result<PivImage, Box<dyn error::Error>> {
    let bytes: Vec<u8> = std::fs::read(path)?;

    let result = Ok(image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .decode()?);

    match result {
        Ok(i) => Ok(PivImage::from_image(i)),
        Err(e) => {
            piv_logger::warning!("Failed to open image file: {}", e);
            Err(e)
        }
    }
}

/// Fits the dimensions of an image to the screen preserving aspect ratio
pub fn fit_dimensions_to_screen(
    width: i32,
    height: i32,
    screen_width: i32,
    screen_height: i32,
) -> (i32, i32) {
    let fit_width: i32 = fit_width_to_screen_height(width, height, screen_height);

    if fit_width <= screen_width {
        (fit_width, screen_height)
    } else {
        (
            screen_width,
            fit_height_to_screen_width(width, height, screen_height),
        )
    }
}

/// Fits the width of an image to the screen height preserving aspect ratio
fn fit_width_to_screen_height(width: i32, height: i32, screen_height: i32) -> i32 {
    (width as f32 * (screen_height as f32 / height as f32)).round() as i32
}

/// Fits the height of an image to the screen width preserving aspect ratio
fn fit_height_to_screen_width(width: i32, height: i32, screen_width: i32) -> i32 {
    (height as f32 * (screen_width as f32 / width as f32)).round() as i32
}
