use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use fltk::app::{self, TimeoutHandle};
use fltk::enums::{Color, ColorDepth, Event};
use fltk::frame::Frame;
use fltk::image::{RgbImage, RgbScaling};
use fltk::prelude::*;
use image::DynamicImage;

use crate::image_ext;

// TODO: Cleanup ai generated file

const DEFAULT_MAX_ZOOM_LEVEL: i32 = 16;

struct ImageBuffer {
    raw_data: Vec<u8>,
    width: i32,
    height: i32,
    depth: ColorDepth,
}

struct CachedRender {
    zoom_level: i32,
    src_x: i32,
    src_y: i32,
    dst_w: i32,
    dst_h: i32,
    scaled_img: RgbImage,
}

struct ImageState {
    image: Option<ImageBuffer>,
    resizer: fir::Resizer,
    dst_buf: Vec<u8>,
    scratch_buf: Vec<u8>,
    display_width: i32,
    display_height: i32,
    zoom_level: i32,
    max_zoom_level: i32,
    offset_x: f32,
    offset_y: f32,
    pending_timeout: Option<TimeoutHandle>,
    cached: Option<CachedRender>,
    on_click: Option<Box<dyn FnMut()>>,
}

#[derive(Clone)]
pub struct ZoomImageElement {
    #[allow(dead_code)]
    frame: Frame,
    state: Rc<RefCell<ImageState>>,
    generation: Rc<Cell<u64>>,
}

impl ZoomImageElement {
    pub fn new() -> Self {
        RgbImage::set_scaling_algorithm(RgbScaling::Bilinear);

        let mut frame = Frame::default().size_of_parent();
        let state = Rc::new(RefCell::new(ImageState {
            image: None,
            resizer: fir::Resizer::new(),
            dst_buf: Vec::new(),
            scratch_buf: Vec::new(),
            display_width: 0,
            display_height: 0,
            zoom_level: 0,
            // TODO: calc max
            max_zoom_level: DEFAULT_MAX_ZOOM_LEVEL,
            offset_x: 0.0,
            offset_y: 0.0,
            pending_timeout: None,
            cached: None,
            on_click: None,
        }));
        let generation = Rc::new(Cell::new(0));

        // 1. Setup Custom Draw with 1-Frame Scaled Image Cache
        let draw_state_source = state.clone();
        frame.draw(move |f| {
            let start = std::time::Instant::now();
            let mut draw_state = draw_state_source.borrow_mut();

            let (img_width, _) = match &draw_state.image {
                Some(image) => (image.width, image.height),
                None => {
                    fltk::draw::draw_rect_fill(f.x(), f.y(), f.w(), f.h(), Color::Black);
                    return;
                }
            };

            let base_scale = if draw_state.display_width > 0 && img_width > 0 {
                draw_state.display_width as f32 / img_width as f32
            } else {
                1.0
            };

            let zoom_level: i32 = draw_state.zoom_level;
            let scale = base_scale * get_zoom_factor(zoom_level);

            let src_x = draw_state.offset_x.max(0.0) as i32;
            let src_y = draw_state.offset_y.max(0.0) as i32;
            let frame_width = f.w();
            let frame_height = f.h();

            // Fast path: reuse cached RgbImage if zoom, offset, and viewport size haven't changed
            if let Some(cache) = &mut draw_state.cached {
                if cache.zoom_level == zoom_level && cache.src_x == src_x && cache.src_y == src_y {
                    let draw_x = f.x() + (frame_width - cache.dst_w) / 2;
                    let draw_y = f.y() + (frame_height - cache.dst_h) / 2;
                    draw_letterbox_bars(
                        f.x(),
                        f.y(),
                        frame_width,
                        frame_height,
                        draw_x,
                        draw_y,
                        cache.dst_w,
                        cache.dst_h,
                    );
                    cache
                        .scaled_img
                        .draw(draw_x, draw_y, cache.dst_w, cache.dst_h);
                    return;
                }
            }

            // Slow path: crop (if needed) and SIMD-resize directly to (dst_w, dst_h) with Hamming
            let created_rgb = {
                let ImageState {
                    image: Some(image),
                    resizer,
                    dst_buf,
                    scratch_buf,
                    ..
                } = &mut *draw_state
                else {
                    return;
                };

                let src_w = ((frame_width as f32 / scale).ceil() as i32).min(image.width - src_x);
                let src_h = ((frame_height as f32 / scale).ceil() as i32).min(image.height - src_y);

                if src_w <= 0 || src_h <= 0 {
                    fltk::draw::draw_rect_fill(
                        f.x(),
                        f.y(),
                        frame_width,
                        frame_height,
                        Color::Black,
                    );
                    return;
                }

                let dst_w = (src_w as f32 * scale).round().max(1.0) as i32;
                let dst_h = (src_h as f32 * scale).round().max(1.0) as i32;

                let is_uncropped =
                    src_x == 0 && src_y == 0 && src_w == image.width && src_h == image.height;

                let src_slice = if is_uncropped {
                    image.raw_data.as_slice()
                } else {
                    let bpp = get_bpp(image.depth);
                    let stride = (image.width * bpp) as usize;
                    let row_bytes = (src_w * bpp) as usize;
                    let needed = (src_w * src_h * bpp) as usize;

                    scratch_buf.clear();
                    if scratch_buf.capacity() < needed {
                        scratch_buf.reserve(needed - scratch_buf.len());
                    }

                    for row in src_y..(src_y + src_h) {
                        let start = (row as usize * stride) + (src_x as usize * bpp as usize);
                        scratch_buf.extend_from_slice(&image.raw_data[start..start + row_bytes]);
                    }

                    scratch_buf.as_slice()
                };

                resize_with_hamming(
                    resizer,
                    dst_buf,
                    src_slice,
                    src_w as u32,
                    src_h as u32,
                    dst_w as u32,
                    dst_h as u32,
                    image.depth,
                )
                .map(|rgb| (rgb, dst_w, dst_h))
            };

            if let Some((mut rgb, dst_w, dst_h)) = created_rgb {
                let draw_x = f.x() + (frame_width - dst_w) / 2;
                let draw_y = f.y() + (frame_height - dst_h) / 2;

                draw_letterbox_bars(
                    f.x(),
                    f.y(),
                    frame_width,
                    frame_height,
                    draw_x,
                    draw_y,
                    dst_w,
                    dst_h,
                );
                rgb.draw(draw_x, draw_y, dst_w, dst_h);

                draw_state.cached = Some(CachedRender {
                    zoom_level,
                    src_x,
                    src_y,
                    dst_w,
                    dst_h,
                    scaled_img: rgb,
                });
            }

            println!("Draw time: {:?}", start.elapsed());
        });

        // 2. Setup Mouse Wheel Zoom
        let event_state_source = state.clone();
        frame.handle(move |f, ev| match ev {
            Event::MouseWheel => {
                let mut event_state = event_state_source.borrow_mut();
                let (img_width, img_height) = match &event_state.image {
                    Some(img) => (img.width, img.height),
                    None => return false,
                };

                let zoom_level_change = match app::event_dy() {
                    app::MouseWheel::Up => 1,
                    app::MouseWheel::Down => -1,
                    _ => return false,
                };

                let new_zoom_level = event_state.zoom_level + zoom_level_change;

                if new_zoom_level < 0 || new_zoom_level > event_state.max_zoom_level {
                    return true;
                }

                let base_scale = if event_state.display_width > 0 && img_width > 0 {
                    event_state.display_width as f32 / img_width as f32
                } else {
                    1.0
                };

                let old_scale = base_scale * get_zoom_factor(event_state.zoom_level);
                event_state.zoom_level = new_zoom_level;
                let new_scale = base_scale * get_zoom_factor(new_zoom_level);

                let frame_width = f.w() as f32;
                let frame_height = f.h() as f32;
                let img_w = img_width as f32;
                let img_h = img_height as f32;

                // Keep the center of the visible image fixed
                let old_vis_w = (frame_width / old_scale).min(img_w);
                let old_vis_h = (frame_height / old_scale).min(img_h);
                let center_x = event_state.offset_x + old_vis_w / 2.0;
                let center_y = event_state.offset_y + old_vis_h / 2.0;

                let new_vis_w = (frame_width / new_scale).min(img_w);
                let new_vis_h = (frame_height / new_scale).min(img_h);

                event_state.offset_x =
                    (center_x - new_vis_w / 2.0).clamp(0.0, (img_w - new_vis_w).max(0.0));
                event_state.offset_y =
                    (center_y - new_vis_h / 2.0).clamp(0.0, (img_h - new_vis_h).max(0.0));
                event_state.cached = None;

                drop(event_state);
                app::redraw();
                true
            }

            Event::Push => {
                let mut cb = event_state_source.borrow_mut().on_click.take();
                if let Some(ref mut f) = cb {
                    f();
                }

                let mut st = event_state_source.borrow_mut();
                if st.on_click.is_none() {
                    st.on_click = cb;
                }
                true
            }
            _ => false,
        });

        Self {
            frame,
            state,
            generation,
        }
    }

    pub fn set_on_click<F: FnMut() + 'static>(&mut self, cb: F) {
        self.state.borrow_mut().on_click = Some(Box::new(cb));
    }

    /// Cancels any pending scheduled load that hasn't started yet.
    pub fn cancel_pending(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));

        let mut st = self.state.borrow_mut();
        if let Some(handle) = st.pending_timeout.take() {
            app::remove_timeout3(handle);
        }
    }

    /// Schedules an image load after a short timeout, canceling any prior unstarted load.
    pub fn load_after_timeout(&self, path: impl Into<PathBuf>, exit_on_load_failure: bool) {
        self.cancel_pending();

        let path = path.into();
        let expected_gen = self.generation.get();
        let gen_ref = self.generation.clone();
        let state_ref = self.state.clone();

        let frame_width = self.frame.w();
        let frame_height = self.frame.h();

        let handle = app::add_timeout3(0.002, move |_| {
            let start = std::time::Instant::now();
            if gen_ref.get() != expected_gen {
                return;
            }

            state_ref.borrow_mut().pending_timeout = None;

            let Ok(dynamic_image) = image_ext::open_image(&path) else {
                if exit_on_load_failure {
                    app::quit();
                }
                return;
            };

            if gen_ref.get() != expected_gen {
                return;
            }

            let (raw_data, width, height, depth) = match dynamic_image {
                DynamicImage::ImageLuma8(i) => {
                    let (w, h) = i.dimensions();
                    (i.into_raw(), w as i32, h as i32, ColorDepth::L8)
                }
                DynamicImage::ImageLumaA8(i) => {
                    let (w, h) = i.dimensions();
                    (i.into_raw(), w as i32, h as i32, ColorDepth::La8)
                }
                DynamicImage::ImageRgb8(i) => {
                    let (w, h) = i.dimensions();
                    (i.into_raw(), w as i32, h as i32, ColorDepth::Rgb8)
                }
                DynamicImage::ImageRgba8(i) => {
                    let (w, h) = i.dimensions();
                    (i.into_raw(), w as i32, h as i32, ColorDepth::Rgba8)
                }
                DynamicImage::ImageLuma16(_) => {
                    let luma = dynamic_image.to_luma8();
                    let (w, h) = luma.dimensions();
                    (luma.into_raw(), w as i32, h as i32, ColorDepth::L8)
                }
                DynamicImage::ImageLumaA16(_) => {
                    let luma_alpha = dynamic_image.to_luma_alpha8();
                    let (w, h) = luma_alpha.dimensions();
                    (luma_alpha.into_raw(), w as i32, h as i32, ColorDepth::La8)
                }
                _ => {
                    if dynamic_image.has_alpha() {
                        let rgba = dynamic_image.into_rgba8();
                        let (w, h) = rgba.dimensions();
                        (rgba.into_raw(), w as i32, h as i32, ColorDepth::Rgba8)
                    } else {
                        let rgb = dynamic_image.into_rgb8();
                        let (w, h) = rgb.dimensions();
                        (rgb.into_raw(), w as i32, h as i32, ColorDepth::Rgb8)
                    }
                }
            };

            {
                let mut st = state_ref.borrow_mut();
                let (display_width, display_height) =
                    image_ext::fit_dimensions_to_screen(width, height, frame_width, frame_height);

                let full_img = ImageBuffer {
                    raw_data,
                    width,
                    height,
                    depth,
                };

                st.image = Some(full_img);
                st.display_width = display_width;
                st.display_height = display_height;
                st.zoom_level = 0;
                st.max_zoom_level = DEFAULT_MAX_ZOOM_LEVEL;
                st.offset_x = 0.0;
                st.offset_y = 0.0;
                st.cached = None;
            }

            app::redraw();
            println!("Load time: {:?}", start.elapsed());
        });

        self.state.borrow_mut().pending_timeout = Some(handle);
    }
}

fn get_zoom_factor(zoom_level: i32) -> f32 {
    const ZOOM_FACTOR: f32 = 1.25;
    return ZOOM_FACTOR.powi(zoom_level);
}

fn get_bpp(depth: ColorDepth) -> i32 {
    match depth {
        ColorDepth::L8 => 1,
        ColorDepth::La8 => 2,
        ColorDepth::Rgb8 => 3,
        ColorDepth::Rgba8 => 4,
    }
}

use fast_image_resize as fir;
use fast_image_resize::images::{Image, ImageRef};

fn resize_with_hamming(
    resizer: &mut fir::Resizer,
    dst_buf: &mut Vec<u8>,
    src_data: &[u8],
    src_w: u32,
    src_h: u32,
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

    let bpp = get_bpp(depth) as usize;
    let needed = (dst_w as usize) * (dst_h as usize) * bpp;
    dst_buf.clear();
    if dst_buf.capacity() < needed {
        dst_buf.reserve(needed - dst_buf.len());
    }
    // SAFETY: fast_image_resize writes all `needed` bytes of `dst_image`
    unsafe {
        dst_buf.set_len(needed);
    }

    let src_image = ImageRef::new(src_w, src_h, src_data, pixel_type).ok()?;
    let mut dst_image =
        Image::from_slice_u8(dst_w, dst_h, dst_buf.as_mut_slice(), pixel_type).ok()?;

    let options =
        fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming));

    resizer.resize(&src_image, &mut dst_image, &options).ok()?;

    RgbImage::new(dst_buf, dst_w as i32, dst_h as i32, depth).ok()
}

fn draw_letterbox_bars(fx: i32, fy: i32, fw: i32, fh: i32, ix: i32, iy: i32, iw: i32, ih: i32) {
    let top_h = (iy - fy).max(0);
    let bottom_y = iy + ih;
    let bottom_h = ((fy + fh) - bottom_y).max(0);
    let left_w = (ix - fx).max(0);
    let right_x = ix + iw;
    let right_w = ((fx + fw) - right_x).max(0);

    if top_h > 0 {
        fltk::draw::draw_rect_fill(fx, fy, fw, top_h, Color::Black);
    }
    if bottom_h > 0 {
        fltk::draw::draw_rect_fill(fx, bottom_y, fw, bottom_h, Color::Black);
    }
    if left_w > 0 {
        fltk::draw::draw_rect_fill(fx, iy, left_w, ih, Color::Black);
    }
    if right_w > 0 {
        fltk::draw::draw_rect_fill(right_x, iy, right_w, ih, Color::Black);
    }
}
