use std::cell::RefCell;
use std::error;

use fast_image_resize as fir;
use fast_image_resize::images::{Image, ImageRef};
use fltk::enums::ColorDepth;

use crate::image_ext::PivImage;

thread_local! {
    static RESIZER: RefCell<fir::Resizer> = RefCell::new(fir::Resizer::new());
}

pub fn scale_source_to_buffer(
    piv_image: &PivImage,
    dest_buffer: &mut Vec<u8>,
    dest_width: u32,
    dest_height: u32,
    filter_type: fir::FilterType,
    crop: Option<fir::CropBox>,
) -> Result<(), Box<dyn error::Error>> {
    let (fir_pixel_type, bpp): (fir::PixelType, u32) = match piv_image.depth {
        ColorDepth::L8 => (fir::PixelType::U8, 1),
        ColorDepth::La8 => (fir::PixelType::U8x2, 2),
        ColorDepth::Rgb8 => (fir::PixelType::U8x3, 3),
        ColorDepth::Rgba8 => (fir::PixelType::U8x4, 4),
    };

    let byte_size: usize =
        usize::try_from(u64::from(dest_width) * u64::from(dest_height) * u64::from(bpp))?;
    dest_buffer.resize(byte_size, 0);

    let fir_source_image = ImageRef::new(
        piv_image.width.cast_unsigned(),
        piv_image.height.cast_unsigned(),
        &piv_image.data,
        fir_pixel_type,
    )?;
    let mut fir_dest_image = Image::from_slice_u8(
        dest_width,
        dest_height,
        dest_buffer.as_mut_slice(),
        fir_pixel_type,
    )?;

    let mut options =
        fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(filter_type));

    if let Some(crop_box) = crop {
        options = options.crop(crop_box.left, crop_box.top, crop_box.width, crop_box.height);
    }

    RESIZER.with_borrow_mut(|f| -> Result<(), Box<dyn error::Error + 'static>> {
        Ok(f.resize(&fir_source_image, &mut fir_dest_image, &options)?)
    })
}
