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

struct ImageState {
    image: Option<ImageBuffer>,
    zoom: f64,
    offset_x: f64,
    offset_y: f64,
    pending_timeout: Option<TimeoutHandle>,
}

// TODO: Clone here?
pub struct ZoomImageElement {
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
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            pending_timeout: None,
        }));
        let generation = Rc::new(Cell::new(0));

        // 1. Setup Custom Draw
        let draw_state_source = state.clone();
        frame.draw(move |f| {
            fltk::draw::draw_rect_fill(f.x(), f.y(), f.w(), f.h(), Color::Black);
            let draw_state = draw_state_source.borrow();

            let Some(image) = &draw_state.image else {
                return;
            };

            // Calculate which sub-rectangle of the source image is visible
            let src_x = draw_state.offset_x.max(0.0) as i32;
            let src_y = draw_state.offset_y.max(0.0) as i32;
            let src_w = ((f.w() as f64 / draw_state.zoom) as i32).min(image.width - src_x);
            let src_h = ((f.h() as f64 / draw_state.zoom) as i32).min(image.height - src_y);

            if src_w <= 0 || src_h <= 0 {
                return;
            }

            let depth: i32 = get_bpp(image.depth);

            let stride = (image.width * depth) as usize;
            let row_bytes = (src_w * depth) as usize;
            let mut sub_buf = Vec::with_capacity((src_w * src_h * depth) as usize);

            for row in src_y..(src_y + src_h) {
                let start = (row as usize * stride) + (src_x as usize * depth as usize);
                sub_buf.extend_from_slice(&image.raw_data[start..start + row_bytes]);
            }

            if let Ok(mut rgb) = RgbImage::new(&sub_buf, src_w, src_h, image.depth) {
                let dst_w = (src_w as f64 * draw_state.zoom) as i32;
                let dst_h = (src_h as f64 * draw_state.zoom) as i32;
                rgb.scale(dst_w, dst_h, false, true);
                rgb.draw(f.x(), f.y(), dst_w, dst_h);
            }
        });

        // 2. Setup Mouse Wheel Zoom
        let event_state_source = state.clone();
        frame.handle(move |f, ev| match ev {
            Event::MouseWheel => {
                let mut event_state = event_state_source.borrow_mut();
                let Some(img) = &event_state.image else {
                    return false;
                };

                let factor = match app::event_dy() {
                    app::MouseWheel::Up => 1.15,
                    app::MouseWheel::Down => 1.0 / 1.15,
                    _ => return false,
                };

                let (mx, my) = app::event_coords();
                let rel_x = (mx - f.x()) as f64;
                let rel_y = (my - f.y()) as f64;

                let img_cursor_x = event_state.offset_x + (rel_x / event_state.zoom);
                let img_cursor_y = event_state.offset_y + (rel_y / event_state.zoom);

                let max_x = (img.width - 1).max(0) as f64;
                let max_y = (img.height - 1).max(0) as f64;

                event_state.zoom = (event_state.zoom * factor).clamp(0.05, 50.0);
                event_state.offset_x =
                    (img_cursor_x - (rel_x / event_state.zoom)).clamp(0.0, max_x);
                event_state.offset_y =
                    (img_cursor_y - (rel_y / event_state.zoom)).clamp(0.0, max_y);

                drop(event_state); // Explicitly release borrow before redraw
                f.redraw();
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

    /// Cancels any pending scheduled load that hasn't started yet.
    pub fn cancel_pending(&self) {
        // Increment generation so even an in-flight callback aborts
        self.generation.set(self.generation.get().wrapping_add(1));

        let mut st = self.state.borrow_mut();
        if let Some(handle) = st.pending_timeout.take() {
            app::remove_timeout3(handle);
        }
    }

    /// Schedules an image load after `delay_secs`, canceling any prior unstarted load.
    pub fn load_after_timeout(&self, path: impl Into<PathBuf>) {
        self.cancel_pending();

        let path = path.into();
        let expected_gen = self.generation.get();
        let gen_ref = self.generation.clone();
        let state_ref = self.state.clone();
        let frame_ref = self.frame.clone();

        let handle = app::add_timeout3(0.02, move |_| {
            if gen_ref.get() != expected_gen {
                return;
            }

            // Clear the stored handle since this timeout has now fired
            state_ref.borrow_mut().pending_timeout = None;

            // Load and decode image
            let Ok(dynamic_image) = image_ext::open_image(&path) else {
                return;
            };

            if gen_ref.get() != expected_gen {
                return;
            }

            let raw_data: Vec<u8>;
            let width: i32;
            let height: i32;
            let depth: ColorDepth;

            match dynamic_image {
                DynamicImage::ImageLuma8(i) => {
                    let (w, h) = i.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = i.into_raw();
                    depth = ColorDepth::L8;
                }
                DynamicImage::ImageLumaA8(i) => {
                    let (w, h) = i.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = i.into_raw();
                    depth = ColorDepth::La8;
                }
                DynamicImage::ImageRgb8(i) => {
                    let (w, h) = i.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = i.into_raw();
                    depth = ColorDepth::Rgb8;
                }
                DynamicImage::ImageRgba8(i) => {
                    let (w, h) = i.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = i.into_raw();
                    depth = ColorDepth::Rgba8;
                }
                DynamicImage::ImageLuma16(_) => {
                    let luma = dynamic_image.to_luma8();
                    let (w, h) = luma.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = luma.into_raw();
                    depth = ColorDepth::L8;
                }
                DynamicImage::ImageLumaA16(_) => {
                    let luma_alpha = dynamic_image.to_luma_alpha8();
                    let (w, h) = luma_alpha.dimensions();
                    width = w as i32;
                    height = h as i32;

                    raw_data = luma_alpha.into_raw();
                    depth = ColorDepth::La8;
                }
                _ => {
                    if dynamic_image.has_alpha() {
                        let rgba = dynamic_image.into_rgba8();
                        let (w, h) = rgba.dimensions();
                        width = w as i32;
                        height = h as i32;

                        raw_data = rgba.into_raw();
                        depth = ColorDepth::Rgb8;
                    } else {
                        let rgb = dynamic_image.into_rgb8();
                        let (w, h) = rgb.dimensions();
                        width = w as i32;
                        height = h as i32;

                        raw_data = rgb.into_raw();
                        depth = ColorDepth::Rgba8;
                    }
                }
            }

            if gen_ref.get() != expected_gen {
                return;
            }

            // Safely update image and reset viewport
            {
                let mut st = state_ref.borrow_mut();
                st.image = Some(ImageBuffer {
                    raw_data: raw_data,
                    width,
                    height,
                    depth: depth,
                });
                st.zoom = 1.0;
                st.offset_x = 0.0;
                st.offset_y = 0.0;
            }

            if let Some(mut w) = frame_ref.window() {
                w.redraw();
            }
        });

        self.state.borrow_mut().pending_timeout = Some(handle);
    }

    // TODO: Is this needed?
    // /// Expose inner fltk element
    // pub fn widget(&mut self) -> &mut Frame {
    //     &mut self.frame
    // }
}

fn get_bpp(depth: ColorDepth) -> i32 {
    match depth {
        ColorDepth::L8 => 1,
        ColorDepth::La8 => 2,
        ColorDepth::Rgb8 => 3,
        ColorDepth::Rgba8 => 4,
    }
}
