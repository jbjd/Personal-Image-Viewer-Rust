use std::error;
use std::io::Cursor;
use std::path::Path;

use fast_image_resize as fir;
use fltk::enums::ColorDepth;
use image::{DynamicImage, GenericImageView, ImageFormat};

use crate::utils::piv_logger;

// TODO: Make width/height u32?

#[allow(dead_code)]
pub struct PivImageMetadata {
    pub original_width: u32,
    pub original_height: u32,
    pub format: ImageFormat,
}

impl PivImageMetadata {
    pub fn new(original_width: u32, original_height: u32, format: ImageFormat) -> Self {
        Self {
            original_width,
            original_height,
            format,
        }
    }
}

pub struct PivImage {
    pub data: Vec<u8>,
    /// Width of image stored in `data`, might differ from original width
    pub width: i32,
    /// Height of image stored in `data`, might differ from original height
    pub height: i32,
    pub depth: ColorDepth,
    #[allow(dead_code)]
    pub metadata: PivImageMetadata,
}

impl PivImage {
    pub fn new(
        data: Vec<u8>,
        width: i32,
        height: i32,
        depth: ColorDepth,
        metadata: PivImageMetadata,
    ) -> Self {
        Self {
            data,
            width,
            height,
            depth,
            metadata,
        }
    }

    pub fn from_image(
        dynamic_image: DynamicImage,
        format: ImageFormat,
        target_width: i32,
        target_height: i32,
    ) -> Result<Self, Box<dyn error::Error>> {
        let (original_width, original_height) = dynamic_image.dimensions();
        let metadata = PivImageMetadata::new(original_width, original_height, format);

        let normalized_image =
            upscale_if_needed(normalize_image(dynamic_image), target_width, target_height)?;

        match normalized_image {
            DynamicImage::ImageLuma8(i) => {
                let (w, h) = i.dimensions();
                Ok(PivImage::new(
                    i.into_raw(),
                    w as i32,
                    h as i32,
                    ColorDepth::L8,
                    metadata,
                ))
            }
            DynamicImage::ImageLumaA8(i) => {
                let (w, h) = i.dimensions();
                Ok(PivImage::new(
                    i.into_raw(),
                    w as i32,
                    h as i32,
                    ColorDepth::La8,
                    metadata,
                ))
            }
            DynamicImage::ImageRgb8(i) => {
                let (w, h) = i.dimensions();
                Ok(PivImage::new(
                    i.into_raw(),
                    w as i32,
                    h as i32,
                    ColorDepth::Rgb8,
                    metadata,
                ))
            }
            DynamicImage::ImageRgba8(i) => {
                let (w, h) = i.dimensions();
                Ok(PivImage::new(
                    i.into_raw(),
                    w as i32,
                    h as i32,
                    ColorDepth::Rgba8,
                    metadata,
                ))
            }
            _ => panic!("Invalid image format"),
        }
    }
}

pub fn open_image<P: AsRef<Path>>(
    path: P,
    target_width: i32,
    target_height: i32,
) -> Result<PivImage, Box<dyn error::Error>> {
    let bytes: Vec<u8> = std::fs::read(path)?;

    let image_reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;

    let format = image_reader.format().ok_or("Bad format")?;

    let decoded_image = image_reader.decode().inspect_err(|e| {
        piv_logger::warning!("Failed to open image file: {}", e);
    })?;

    Ok(PivImage::from_image(
        decoded_image,
        format,
        target_width,
        target_height,
    )?)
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

// TODO: Clean up function, decide on Lanczos or not
fn upscale_if_needed(
    img: DynamicImage,
    target_width: i32,
    target_height: i32,
) -> Result<DynamicImage, Box<dyn error::Error>> {
    let w = img.width();
    let h = img.height();

    if w >= (target_width as u32) || h >= (target_height as u32) {
        return Ok(img);
    }

    let (dst_wi, dst_hi) = fit_dimensions(w as i32, h as i32, target_width, target_height);
    let dst_w = dst_wi as u32;
    let dst_h = dst_hi as u32;

    let (pixel_type, channels) = match &img {
        DynamicImage::ImageLuma8(_) => (fir::PixelType::U8, 1),
        DynamicImage::ImageLumaA8(_) => (fir::PixelType::U8x2, 2),
        DynamicImage::ImageRgb8(_) => (fir::PixelType::U8x3, 3),
        DynamicImage::ImageRgba8(_) => (fir::PixelType::U8x4, 4),
        _ => unreachable!(),
    };

    let src_image = fir::images::ImageRef::new(w, h as u32, img.as_bytes(), pixel_type)?;
    let mut dst_buf = vec![0u8; (dst_w as usize) * (dst_h as usize) * channels];
    let mut dst_image =
        fir::images::Image::from_slice_u8(dst_w as u32, dst_h as u32, &mut dst_buf, pixel_type)?;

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

// TODO: Test these

/// Fits the dimensions of an image to target, preserving aspect ratio
pub fn fit_dimensions(
    width: i32,
    height: i32,
    target_width: i32,
    target_height: i32,
) -> (i32, i32) {
    let fit_width: i32 = fit_width_to_target_height(width, height, target_height);

    if fit_width <= target_width {
        (fit_width, target_height)
    } else {
        (
            target_width,
            fit_height_to_target_width(width, height, target_height),
        )
    }
}

/// Fits the width of an image to target height, preserving aspect ratio
fn fit_width_to_target_height(width: i32, height: i32, target_height: i32) -> i32 {
    (width as f32 * (target_height as f32 / height as f32)).round() as i32
}

/// Fits the height of an image to target width, preserving aspect ratio
fn fit_height_to_target_width(width: i32, height: i32, target_width: i32) -> i32 {
    (height as f32 * (target_width as f32 / width as f32)).round() as i32
}
