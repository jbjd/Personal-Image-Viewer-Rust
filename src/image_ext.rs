use std::error;
use std::path::Path;

use image::DynamicImage;

pub fn open_image<P: AsRef<Path>>(path: P) -> Result<DynamicImage, Box<dyn error::Error>> {
    let result: Result<DynamicImage, Box<dyn error::Error>> = (|| {
        Ok(image::ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?)
    })();

    match result {
        Ok(i) => Ok(normalize_image(i)),
        Err(e) => {
            crate::log_ext::warning!("Failed to open image file: {}", e);
            Err(e)
        }
    }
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
