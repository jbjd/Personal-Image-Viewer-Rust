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

struct ImageBuffer {
    raw_data: Vec<u8>,
    width: i32,
    height: i32,
    depth: ColorDepth,
}

struct CachedRender {
    zoom: f64,
    src_x: i32,
    src_y: i32,
    dst_w: i32,
    dst_h: i32,
    scaled_img: RgbImage,
}

struct ImageState {
    image: Option<ImageBuffer>,
    display_width: i32,
    display_height: i32,
    zoom: f64,
    offset_x: f64,
    offset_y: f64,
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
            display_width: 0,
            display_height: 0,
            zoom: 1.0,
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
            fltk::draw::draw_rect_fill(f.x(), f.y(), f.w(), f.h(), Color::Black);
            let mut draw_state = draw_state_source.borrow_mut();

            let (img_width, _) = match &draw_state.image {
                Some(image) => (image.width, image.height),
                None => return,
            };

            // At zoom == 1.0, scale maps image.width -> display_width
            let base_scale = if draw_state.display_width > 0 && img_width > 0 {
                draw_state.display_width as f64 / img_width as f64
            } else {
                1.0
            };
            let scale = base_scale * draw_state.zoom;

            let src_x = draw_state.offset_x.max(0.0) as i32;
            let src_y = draw_state.offset_y.max(0.0) as i32;
            let frame_width = f.w();
            let frame_height = f.h();
            let zoom = draw_state.zoom;

            // Fast path: reuse cached RgbImage if zoom, offset, and viewport size haven't changed
            if let Some(cache) = &mut draw_state.cached {
                if cache.zoom == zoom && cache.src_x == src_x && cache.src_y == src_y {
                    let draw_x = f.x() + (frame_width - cache.dst_w) / 2;
                    let draw_y = f.y() + (frame_height - cache.dst_h) / 2;
                    cache
                        .scaled_img
                        .draw(draw_x, draw_y, cache.dst_w, cache.dst_h);
                    return;
                }
            }

            // Slow path: read source image in a short immutable scope, then write cache
            let cropped = {
                let Some(image) = &draw_state.image else {
                    return;
                };

                let src_w = ((frame_width as f64 / scale).ceil() as i32).min(image.width - src_x);
                let src_h = ((frame_height as f64 / scale).ceil() as i32).min(image.height - src_y);

                if src_w <= 0 || src_h <= 0 {
                    return;
                }

                let bpp: i32 = get_bpp(image.depth);
                let stride: usize = (image.width * bpp) as usize;
                let row_bytes: usize = (src_w * bpp) as usize;
                let mut buffer = Vec::with_capacity((src_w * src_h * bpp) as usize);

                for row in src_y..(src_y + src_h) {
                    let start = (row as usize * stride) + (src_x as usize * bpp as usize);
                    buffer.extend_from_slice(&image.raw_data[start..start + row_bytes]);
                }

                (buffer, src_w, src_h, image.depth)
            };

            let (sub_buf, src_w, src_h, depth) = cropped;
            if let Ok(mut rgb) = RgbImage::new(&sub_buf, src_w, src_h, depth) {
                let dst_w = (src_w as f64 * scale).round() as i32;
                let dst_h = (src_h as f64 * scale).round() as i32;
                let draw_x = f.x() + (frame_width - dst_w) / 2;
                let draw_y = f.y() + (frame_height - dst_h) / 2;

                rgb.scale(dst_w, dst_h, false, true);
                rgb.draw(draw_x, draw_y, dst_w, dst_h);

                draw_state.cached = Some(CachedRender {
                    zoom: draw_state.zoom,
                    src_x,
                    src_y,
                    dst_w,
                    dst_h,
                    scaled_img: rgb,
                });
            }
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

                let factor = match app::event_dy() {
                    app::MouseWheel::Up => 1.15,
                    app::MouseWheel::Down => 1.0 / 1.15,
                    _ => return false,
                };

                let base_scale = if event_state.display_width > 0 && img_width > 0 {
                    event_state.display_width as f64 / img_width as f64
                } else {
                    1.0
                };

                let old_scale = base_scale * event_state.zoom;
                event_state.zoom = (event_state.zoom * factor).clamp(0.05, 50.0);
                let new_scale = base_scale * event_state.zoom;

                let frame_w = f.w() as f64;
                let frame_h = f.h() as f64;
                let img_w = img_width as f64;
                let img_h = img_height as f64;

                // Keep the center of the visible image fixed
                let old_vis_w = (frame_w / old_scale).min(img_w);
                let old_vis_h = (frame_h / old_scale).min(img_h);
                let center_x = event_state.offset_x + old_vis_w / 2.0;
                let center_y = event_state.offset_y + old_vis_h / 2.0;

                let new_vis_w = (frame_w / new_scale).min(img_w);
                let new_vis_h = (frame_h / new_scale).min(img_h);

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

        let handle = app::add_timeout3(0.02, move |_| {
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
                st.image = Some(ImageBuffer {
                    raw_data,
                    width,
                    height,
                    depth,
                });
                let (display_width, display_height) =
                    image_ext::fit_dimensions_to_screen(width, height, frame_width, frame_height);
                st.display_width = display_width;
                st.display_height = display_height;
                st.zoom = 1.0;
                st.offset_x = 0.0;
                st.offset_y = 0.0;
                st.cached = None; // Invalidate cache for new image
            }

            app::redraw();
        });

        self.state.borrow_mut().pending_timeout = Some(handle);
    }
}

fn get_bpp(depth: ColorDepth) -> i32 {
    match depth {
        ColorDepth::L8 => 1,
        ColorDepth::La8 => 2,
        ColorDepth::Rgb8 => 3,
        ColorDepth::Rgba8 => 4,
    }
}
