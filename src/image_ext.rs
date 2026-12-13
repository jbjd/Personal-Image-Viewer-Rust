use std::error;
use std::path::Path;

use image::DynamicImage;

use crate::utils::piv_logger;

pub fn open_image<P: AsRef<Path>>(path: P) -> Result<DynamicImage, Box<dyn error::Error>> {
    let result: Result<DynamicImage, Box<dyn error::Error>> = (|| {
        let bytes = std::fs::read(path)?;
        Ok(image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()?
            .decode()?)
    })();

    match result {
        Ok(i) => Ok(normalize_image(i)),
        Err(e) => {
            piv_logger::warning!("Failed to open image file: {}", e);
            Err(e)
        }
    }
}

pub fn fit_dimensions_to_screen(
    width: i32,
    height: i32,
    screen_width: i32,
    screen_height: i32,
) -> (i32, i32) {
    let fit_width: i32 = fit_width_to_sceen_height(width, height, screen_height);

    if fit_width <= screen_width {
        (fit_width, screen_height)
    } else {
        (
            screen_width,
            fit_height_to_sceen_width(width, height, screen_height),
        )
    }
}

fn fit_width_to_sceen_height(width: i32, height: i32, screen_height: i32) -> i32 {
    (width as f32 * (screen_height as f32 / height as f32)).round() as i32
}

fn fit_height_to_sceen_width(width: i32, height: i32, screen_width: i32) -> i32 {
    (height as f32 * (screen_width as f32 / width as f32)).round() as i32
}

fn normalize_image(dynamic_image: DynamicImage) -> DynamicImage {
    match dynamic_image {
        DynamicImage::ImageLuma8(_) => dynamic_image,
        DynamicImage::ImageLumaA8(_) => dynamic_image,
        DynamicImage::ImageRgb8(_) => dynamic_image,
        DynamicImage::ImageRgba8(_) => dynamic_image,
        DynamicImage::ImageLuma16(_) => dynamic_image.to_luma8().into(),
        DynamicImage::ImageLumaA16(_) => dynamic_image.to_luma_alpha8().into(),
        _ => {
            if dynamic_image.has_alpha() {
                dynamic_image.into_rgba8().into()
            } else {
                dynamic_image.into_rgb8().into()
            }
        }
    }
}
