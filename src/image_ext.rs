use std::error;
use std::io::Cursor;
use std::path::Path;

use fast_image_resize as fir;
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
            _ => panic!("Invalid image format"),
        }
    }
}

pub fn open_image<P: AsRef<Path>>(
    path: P,
    min_w: u32,
    min_h: u32,
) -> Result<PivImage, Box<dyn error::Error>> {
    let bytes: Vec<u8> = std::fs::read(path)?;

    let img = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .decode()
        .inspect_err(|e| {
            piv_logger::warning!("Failed to open image file: {}", e);
        })?;

    let img = upscale_if_needed(normalize_image(img), min_w, min_h)?;
    Ok(PivImage::from_image(img))
}

fn normalize_image(dynamic_image: DynamicImage) -> DynamicImage {
    match dynamic_image {
        DynamicImage::ImageLuma8(_)
        | DynamicImage::ImageLumaA8(_)
        | DynamicImage::ImageRgb8(_)
        | DynamicImage::ImageRgba8(_) => dynamic_image,
        i @ DynamicImage::ImageLuma16(_) => DynamicImage::ImageLuma8(i.into_luma8()),
        i @ DynamicImage::ImageLumaA16(_) => DynamicImage::ImageLumaA8(i.into_luma_alpha8()),
        i => {
            if i.has_alpha() {
                DynamicImage::ImageRgba8(i.into_rgba8())
            } else {
                DynamicImage::ImageRgb8(i.into_rgb8())
            }
        }
    }
}

fn upscale_if_needed(
    img: DynamicImage,
    min_w: u32,
    min_h: u32,
) -> Result<DynamicImage, Box<dyn error::Error>> {
    let (w, h) = (img.width(), img.height());

    // Only upscale if both dimensions are smaller than the minimum threshold
    // (Use `||` instead of `&&` if you want at least one side to reach `min_w` or `min_h`)
    if w == 0 || h == 0 || (w >= min_w && h >= min_h) {
        return Ok(img);
    }

    // Calculate uniform scale factor preserving aspect ratio so image meets min_w x min_h
    let scale = (min_w as f64 / w as f64).max(min_h as f64 / h as f64);
    let dst_w = ((w as f64) * scale).round() as u32;
    let dst_h = ((h as f64) * scale).round() as u32;

    let (pixel_type, channels) = match &img {
        DynamicImage::ImageLuma8(_) => (fir::PixelType::U8, 1),
        DynamicImage::ImageLumaA8(_) => (fir::PixelType::U8x2, 2),
        DynamicImage::ImageRgb8(_) => (fir::PixelType::U8x3, 3),
        DynamicImage::ImageRgba8(_) => (fir::PixelType::U8x4, 4),
        _ => unreachable!(),
    };

    let src_image = fir::images::ImageRef::new(w, h, img.as_bytes(), pixel_type)?;
    let mut dst_buf = vec![0u8; (dst_w as usize) * (dst_h as usize) * channels];
    let mut dst_image = fir::images::Image::from_slice_u8(dst_w, dst_h, &mut dst_buf, pixel_type)?;

    let mut resizer = fir::Resizer::new();
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3));

    resizer.resize(&src_image, &mut dst_image, &options)?;

    // Wrap the upscaled buffer back into DynamicImage (or construct PivImage directly!)
    let upscaled = match img {
        DynamicImage::ImageLuma8(_) => {
            DynamicImage::ImageLuma8(image::GrayImage::from_raw(dst_w, dst_h, dst_buf).unwrap())
        }
        DynamicImage::ImageLumaA8(_) => DynamicImage::ImageLumaA8(
            image::GrayAlphaImage::from_raw(dst_w, dst_h, dst_buf).unwrap(),
        ),
        DynamicImage::ImageRgb8(_) => {
            DynamicImage::ImageRgb8(image::RgbImage::from_raw(dst_w, dst_h, dst_buf).unwrap())
        }
        DynamicImage::ImageRgba8(_) => {
            DynamicImage::ImageRgba8(image::RgbaImage::from_raw(dst_w, dst_h, dst_buf).unwrap())
        }
        _ => unreachable!(),
    };

    Ok(upscaled)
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
