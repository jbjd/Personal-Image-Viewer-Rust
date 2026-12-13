use std::cell::RefCell;
use std::error;
use std::io::Cursor;
use std::path::Path;

use fast_image_resize as fir;
use fltk::enums::ColorDepth;
use fltk::image::RgbImage;
use image::DynamicImage;
use turbojpeg::{Decompressor, Image as TjImage, PixelFormat, ScalingFactor};

use crate::utils::piv_logger;

const JPEG_MAGIC: [u8; 3] = [0xff, 0xd8, 0xff];

thread_local! {
    static TJ_DECOMPRESSOR: RefCell<Option<Decompressor>> = const { RefCell::new(None) };
    // Reusable scratch buffer so TurboJPEG doesn't reallocate on every pan/zoom
    static TJ_SCRATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

pub struct PivImage {
    /// Decoded pixel buffer (None if using lazy JPEG decoding, or holds base image)
    data: Option<Vec<u8>>,
    /// Raw compressed JPEG bytes for fast DCT-scaled decodes
    raw_jpeg: Option<Vec<u8>>,
    pub width: i32,
    pub height: i32,
    pub depth: ColorDepth,
}

impl PivImage {
    pub fn new(
        data: Option<Vec<u8>>,
        raw_jpeg: Option<Vec<u8>>,
        width: i32,
        height: i32,
        depth: ColorDepth,
    ) -> Self {
        Self {
            data,
            raw_jpeg,
            width,
            height,
            depth,
        }
    }

    pub fn from_image(dynamic_image: DynamicImage) -> Self {
        match dynamic_image {
            DynamicImage::ImageLuma8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(Some(i.into_raw()), None, w as i32, h as i32, ColorDepth::L8)
            }
            DynamicImage::ImageLumaA8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(
                    Some(i.into_raw()),
                    None,
                    w as i32,
                    h as i32,
                    ColorDepth::La8,
                )
            }
            DynamicImage::ImageRgb8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(
                    Some(i.into_raw()),
                    None,
                    w as i32,
                    h as i32,
                    ColorDepth::Rgb8,
                )
            }
            DynamicImage::ImageRgba8(i) => {
                let (w, h) = i.dimensions();
                PivImage::new(
                    Some(i.into_raw()),
                    None,
                    w as i32,
                    h as i32,
                    ColorDepth::Rgba8,
                )
            }
            DynamicImage::ImageLuma16(_) => {
                let luma = dynamic_image.to_luma8();
                let (w, h) = luma.dimensions();
                PivImage::new(
                    Some(luma.into_raw()),
                    None,
                    w as i32,
                    h as i32,
                    ColorDepth::L8,
                )
            }
            DynamicImage::ImageLumaA16(_) => {
                let luma_alpha = dynamic_image.to_luma_alpha8();
                let (w, h) = luma_alpha.dimensions();
                PivImage::new(
                    Some(luma_alpha.into_raw()),
                    None,
                    w as i32,
                    h as i32,
                    ColorDepth::La8,
                )
            }
            _ => {
                if dynamic_image.has_alpha() {
                    let rgba = dynamic_image.into_rgba8();
                    let (w, h) = rgba.dimensions();
                    PivImage::new(
                        Some(rgba.into_raw()),
                        None,
                        w as i32,
                        h as i32,
                        ColorDepth::Rgba8,
                    )
                } else {
                    let rgb = dynamic_image.into_rgb8();
                    let (w, h) = rgb.dimensions();
                    PivImage::new(
                        Some(rgb.into_raw()),
                        None,
                        w as i32,
                        h as i32,
                        ColorDepth::Rgb8,
                    )
                }
            }
        }
    }

    pub fn render_with_hamming(
        &self,
        resizer: &mut fir::Resizer,
        dst_buf: &mut Vec<u8>,
        crop: Option<fir::CropBox>,
        dst_w: u32,
        dst_h: u32,
    ) -> Option<RgbImage> {
        // Fast path: JPEG with raw bytes available -> DCT scale before Hamming
        if let Some(jpeg_bytes) = &self.raw_jpeg {
            return self.render_jpeg_with_hamming(jpeg_bytes, resizer, dst_buf, crop, dst_w, dst_h);
        }

        // Standard path: PNG, WebP, GIF, or already-decoded pixels
        let src_data = self.data.as_deref()?;
        Self::run_hamming(
            resizer,
            dst_buf,
            src_data,
            self.width as u32,
            self.height as u32,
            crop,
            dst_w,
            dst_h,
            self.depth,
        )
    }

    fn render_jpeg_with_hamming(
        &self,
        jpeg_bytes: &[u8],
        resizer: &mut fir::Resizer,
        dst_buf: &mut Vec<u8>,
        crop: Option<fir::CropBox>,
        dst_w: u32,
        dst_h: u32,
    ) -> Option<RgbImage> {
        // 1. Determine required source resolution (accounting for zoom crop)
        let (req_w, req_h) = match &crop {
            Some(c) => (
                ((dst_w as f64) * (self.width as f64 / c.width)).ceil() as u32,
                ((dst_h as f64) * (self.height as f64 / c.height)).ceil() as u32,
            ),
            None => (dst_w, dst_h),
        };

        let factor = Self::best_scaling_factor(self.width as u32, self.height as u32, req_w, req_h);

        TJ_DECOMPRESSOR.with(|cell| {
            let mut borrow = cell.borrow_mut();
            let decompressor = match borrow.as_mut() {
                Some(d) => d,
                None => borrow.insert(Decompressor::new().ok()?),
            };

            decompressor.set_scaling_factor(factor).ok()?;
            let scaled_header = decompressor.read_header(jpeg_bytes).ok()?.scaled(factor);
            let scaled_w = scaled_header.width as u32;
            let scaled_h = scaled_header.height as u32;

            // Choose pixel format matching self.depth (Grayscale vs RGB)
            let (tj_fmt, bpp) = match self.depth {
                ColorDepth::L8 => (PixelFormat::GRAY, 1),
                _ => (PixelFormat::RGB, 3),
            };

            let pitch = (scaled_w as usize) * bpp;
            let needed = pitch * (scaled_h as usize);

            TJ_SCRATCH.with(|scratch_cell| {
                let mut scratch = scratch_cell.borrow_mut();
                scratch.clear();
                if scratch.capacity() < needed {
                    scratch.reserve(needed);
                }
                unsafe {
                    scratch.set_len(needed);
                }

                let output = TjImage {
                    pixels: scratch.as_mut_slice(),
                    width: scaled_w as usize,
                    pitch,
                    height: scaled_h as usize,
                    format: tj_fmt,
                };

                decompressor.decompress(jpeg_bytes, output).ok()?;

                // 2. Rescale the CropBox to match the DCT-scaled dimensions
                let scaled_crop = crop.map(|c| {
                    let sx = (scaled_w as f64) / (self.width as f64);
                    let sy = (scaled_h as f64) / (self.height as f64);
                    fir::CropBox {
                        left: c.left * sx,
                        top: c.top * sy,
                        width: c.width * sx,
                        height: c.height * sy,
                    }
                });

                // 3. Run Hamming on the already-shrunk DCT buffer
                Self::run_hamming(
                    resizer,
                    dst_buf,
                    &scratch,
                    scaled_w,
                    scaled_h,
                    scaled_crop,
                    dst_w,
                    dst_h,
                    self.depth,
                )
            })
        })
    }

    /// Picks the smallest standard libjpeg-turbo factor that is still >= target size
    fn best_scaling_factor(
        orig_w: u32,
        orig_h: u32,
        target_w: u32,
        target_h: u32,
    ) -> ScalingFactor {
        const FACTORS: [ScalingFactor; 3] = [
            ScalingFactor::ONE_EIGHTH,
            ScalingFactor::ONE_QUARTER,
            ScalingFactor::ONE_HALF,
        ];

        FACTORS
            .into_iter()
            .find(|&f| {
                let sw = (orig_w * f.num() as u32).div_ceil(f.denom() as u32);
                let sh = (orig_h * f.num() as u32).div_ceil(f.denom() as u32);
                sw >= target_w && sh >= target_h
            })
            .unwrap_or(ScalingFactor::ONE)
    }

    #[allow(clippy::too_many_arguments)]
    fn run_hamming(
        resizer: &mut fir::Resizer,
        dst_buf: &mut Vec<u8>,
        src_data: &[u8],
        full_w: u32,
        full_h: u32,
        crop: Option<fir::CropBox>,
        dst_w: u32,
        dst_h: u32,
        depth: ColorDepth,
    ) -> Option<RgbImage> {
        let pixel_type = match depth {
            ColorDepth::L8 => fir::PixelType::U8,
            ColorDepth::La8 => fir::PixelType::U8x2,
            ColorDepth::Rgb8 => fir::PixelType::U8x3,
            ColorDepth::Rgba8 => fir::PixelType::U8x4,
        };

        let bpp = match depth {
            ColorDepth::L8 => 1,
            ColorDepth::La8 => 2,
            ColorDepth::Rgb8 => 3,
            ColorDepth::Rgba8 => 4,
        };

        let needed = (dst_w as usize) * (dst_h as usize) * bpp;
        dst_buf.clear();
        if dst_buf.capacity() < needed {
            dst_buf.reserve(needed - dst_buf.len());
        }
        unsafe {
            dst_buf.set_len(needed);
        }

        let src_image = fir::images::ImageRef::new(full_w, full_h, src_data, pixel_type).ok()?;
        let mut dst_image =
            fir::images::Image::from_slice_u8(dst_w, dst_h, dst_buf.as_mut_slice(), pixel_type)
                .ok()?;

        let mut options = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming));
        if let Some(crop_box) = crop {
            options = options.crop(crop_box.left, crop_box.top, crop_box.width, crop_box.height);
        }

        resizer.resize(&src_image, &mut dst_image, &options).ok()?;

        RgbImage::new(dst_buf, dst_w as i32, dst_h as i32, depth).ok()
    }
}

pub fn open_image<P: AsRef<Path>>(path: P) -> Result<PivImage, Box<dyn error::Error>> {
    let bytes: Vec<u8> = std::fs::read(path)?;

    if bytes.starts_with(&JPEG_MAGIC) {
        return decode_jpeg(bytes).inspect_err(|_e| {
            piv_logger::warning!("Failed to open JPEG file: {}", _e);
        });
    }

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

fn decode_jpeg(bytes: Vec<u8>) -> Result<PivImage, Box<dyn error::Error>> {
    let header = TJ_DECOMPRESSOR.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let decompressor = match borrow.as_mut() {
            Some(d) => d,
            None => borrow.insert(Decompressor::new()?),
        };

        decompressor.read_header(&bytes)
    })?;

    let depth = match header.subsamp {
        turbojpeg::Subsamp::Gray => ColorDepth::L8,
        _ => ColorDepth::Rgb8,
    };

    Ok(PivImage::new(
        None,        // pixels: None (decoded lazily in render_jpeg_with_hamming)
        Some(bytes), // raw_jpeg: compressed JPEG bytes
        header.width as i32,
        header.height as i32,
        depth,
    ))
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
