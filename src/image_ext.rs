pub mod resize;

use std::error;
use std::io::Cursor;
use std::path::Path;

use fast_image_resize::FilterType;
use fltk::enums::ColorDepth;
use image::{DynamicImage, ImageFormat};

use crate::image_ext::resize::scale_source_to_buffer;
use crate::utils::piv_logger;

#[allow(dead_code)]
pub struct PivImageMetadata {
    pub original_width: i32,
    pub original_height: i32,
    pub format: ImageFormat,
}

impl PivImageMetadata {
    pub fn new(original_width: i32, original_height: i32, format: ImageFormat) -> Self {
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
        frame_width: i32,
        frame_height: i32,
    ) -> Result<Self, Box<dyn error::Error>> {
        let width = i32::try_from(dynamic_image.width())?;
        let height = i32::try_from(dynamic_image.height())?;
        let metadata = PivImageMetadata::new(width, height, format);

        let normalized_image: DynamicImage = normalize_image(dynamic_image);

        let mut piv_image: PivImage = match normalized_image {
            DynamicImage::ImageLuma8(i) => {
                PivImage::new(i.into_raw(), width, height, ColorDepth::L8, metadata)
            }
            DynamicImage::ImageLumaA8(i) => {
                PivImage::new(i.into_raw(), width, height, ColorDepth::La8, metadata)
            }
            DynamicImage::ImageRgb8(i) => {
                PivImage::new(i.into_raw(), width, height, ColorDepth::Rgb8, metadata)
            }
            DynamicImage::ImageRgba8(i) => {
                PivImage::new(i.into_raw(), width, height, ColorDepth::Rgba8, metadata)
            }
            _ => unreachable!(),
        };

        piv_image
            .upscale_if_needed(frame_width, frame_height)
            .map(|()| piv_image)
    }

    fn upscale_if_needed(
        &mut self,
        frame_width: i32,
        frame_height: i32,
    ) -> Result<(), Box<dyn error::Error>> {
        if self.width >= frame_width || self.height >= frame_height {
            return Ok(());
        }

        let (dest_width, dest_height): (i32, i32) =
            fit_dimensions(self.width, self.height, frame_width, frame_height);

        let mut dest_buffer = Vec::new();

        scale_source_to_buffer(
            self,
            &mut dest_buffer,
            dest_width.cast_unsigned(),
            dest_height.cast_unsigned(),
            FilterType::CatmullRom,
            None,
        )
        .map(|()| {
            self.data = dest_buffer;
            self.width = dest_width;
            self.height = dest_height;
        })
    }
}

pub fn open_image<P: AsRef<Path>>(
    path: P,
    frame_width: i32,
    frame_height: i32,
) -> Result<PivImage, Box<dyn error::Error>> {
    let bytes: Vec<u8> = std::fs::read(path)?;

    let image_reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;

    let format = image_reader.format().ok_or("Bad format")?;

    let decoded_image = image_reader.decode().inspect_err(|e| {
        piv_logger::warning!("Failed to open image file: {}", e);
    })?;

    PivImage::from_image(decoded_image, format, frame_width, frame_height)
}

fn normalize_image(dynamic_image: DynamicImage) -> DynamicImage {
    match dynamic_image {
        DynamicImage::ImageLuma8(_)
        | DynamicImage::ImageLumaA8(_)
        | DynamicImage::ImageRgb8(_)
        | DynamicImage::ImageRgba8(_) => dynamic_image,
        DynamicImage::ImageLuma16(_) => DynamicImage::ImageLuma8(dynamic_image.into_luma8()),
        DynamicImage::ImageLumaA16(_) => {
            DynamicImage::ImageLumaA8(dynamic_image.into_luma_alpha8())
        }
        _ => {
            if dynamic_image.has_alpha() {
                DynamicImage::ImageRgba8(dynamic_image.into_rgba8())
            } else {
                DynamicImage::ImageRgb8(dynamic_image.into_rgb8())
            }
        }
    }
}

// TODO: Test these

/// Fits the dimensions of an image into the frame size, preserving aspect ratio
pub fn fit_dimensions(width: i32, height: i32, frame_width: i32, frame_height: i32) -> (i32, i32) {
    let fit_width: i32 = fit_width_to_frame_height(width, height, frame_height);

    if fit_width <= frame_width {
        (fit_width, frame_height)
    } else {
        (
            frame_width,
            fit_height_to_frame_width(width, height, frame_width),
        )
    }
}

/// Fits the width of an image to frame height, preserving aspect ratio
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn fit_width_to_frame_height(width: i32, height: i32, frame_height: i32) -> i32 {
    (width as f32 * (frame_height as f32 / height as f32)).round() as i32
}

/// Fits the height of an image to target width, preserving aspect ratio
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn fit_height_to_frame_width(width: i32, height: i32, frame_width: i32) -> i32 {
    (height as f32 * (frame_width as f32 / width as f32)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Should correctly fit dimensions based on a provided frame
    #[test]
    fn test_normalize_height() {
        assert_eq!(
            fit_dimensions(200, 1080, 1920, 1080),
            (200, 1080),
            "Should keep values already fit to height"
        );

        assert_eq!(
            fit_dimensions(200, 540, 1920, 1080),
            (400, 1080),
            "Should fit to height"
        );

        assert_eq!(
            fit_dimensions(192, 54, 1920, 1080),
            (1920, 540),
            "Should fit to width"
        );
    }
}
