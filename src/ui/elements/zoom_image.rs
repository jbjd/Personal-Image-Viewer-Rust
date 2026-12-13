use std::cell::{Cell, RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;

use fast_image_resize as fir;
use fast_image_resize::images::{Image, ImageRef};
use fltk::app::{self, MouseButton, TimeoutHandle};
use fltk::enums::{Color, ColorDepth, Event};
use fltk::frame::Frame;
use fltk::image::{RgbImage, RgbScaling};
use fltk::prelude::*;
use image::DynamicImage;

use crate::image_ext;
use crate::utils::fltk_ext::is_right_mouse_held;
use crate::utils::piv_logger;

// TODO: Cleanup ai generated file
// TODO: File seems like it should be split, a UI part and an image load part

const DEFAULT_MAX_ZOOM_LEVEL: i32 = 16;

struct ImageBuffer {
    raw_data: Vec<u8>,
    width: i32,
    height: i32,
    depth: ColorDepth,
}

struct CachedRender {
    zoom_level: i32,
    x: i32,
    y: i32,
    offset_x: i32,
    offset_y: i32,
    dst_w: i32,
    dst_h: i32,
    scaled_img: RgbImage,
}

struct ImageState {
    image: Option<ImageBuffer>,
    resizer: fir::Resizer,
    dst_buf: Vec<u8>,
    display_width: i32,
    display_height: i32,
    zoom_level: i32,
    max_zoom_level: i32,
    x: i32,
    y: i32,
    cached: Option<CachedRender>,
    on_click: Option<Box<dyn FnMut()>>,
}

#[derive(Clone)]
pub struct ZoomImageElement {
    #[allow(dead_code)]
    frame: Frame,
    state: Rc<RefCell<ImageState>>,
    generation: Rc<Cell<u64>>,
    image_load_timeout: Rc<Cell<Option<TimeoutHandle>>>,
}

impl ZoomImageElement {
    pub fn new() -> Self {
        RgbImage::set_scaling_algorithm(RgbScaling::Bilinear);

        let mut frame = Frame::default().size_of_parent();
        let state = Rc::new(RefCell::new(ImageState {
            image: None,
            resizer: fir::Resizer::new(),
            dst_buf: Vec::new(),
            display_width: 0,
            display_height: 0,
            zoom_level: 0,
            // TODO: calc max
            max_zoom_level: DEFAULT_MAX_ZOOM_LEVEL,
            x: 0,
            y: 0,
            cached: None,
            on_click: None,
        }));
        let generation = Rc::new(Cell::new(0));

        let draw_state_source = state.clone();
        frame.draw(move |f| {
            let mut draw_state = draw_state_source.borrow_mut();

            let frame_x = f.x();
            let frame_y = f.y();
            let frame_width = f.w();
            let frame_height = f.h();

            fltk::draw::draw_rect_fill(frame_x, frame_y, frame_width, frame_height, Color::Black);

            let (img_width, _) = match &draw_state.image {
                Some(image) => (image.width, image.height),
                None => return,
            };

            let zoom_level: i32 = draw_state.zoom_level;
            let x = draw_state.x;
            let y = draw_state.y;

            // Fast path: reuse cached RgbImage if zoom level and coords are the same
            if let Some(cached) = &mut draw_state.cached {
                if cached.zoom_level == zoom_level && cached.x == x && cached.y == y {
                    let draw_x = frame_x + cached.offset_x;
                    let draw_y = frame_y + cached.offset_y;

                    cached
                        .scaled_img
                        .draw(draw_x, draw_y, cached.dst_w, cached.dst_h);
                    return;
                }
            }

            // Slow path: zero-copy crop + Hamming resize directly to visible destination size
            let hammed_rgb: Option<(RgbImage, i32, i32, i32, i32)> = {
                let scale = draw_state.current_scale(img_width);
                let ImageState {
                    image: Some(image),
                    resizer,
                    dst_buf,
                    ..
                } = &mut *draw_state
                else {
                    return;
                };

                // Image-space top-left crop coordinates
                let crop_x = if x < 0 {
                    (-x as f32 / scale).floor() as i32
                } else {
                    0
                };
                let crop_y = if y < 0 {
                    (-y as f32 / scale).floor() as i32
                } else {
                    0
                };

                // Preserve sub-pixel alignment when panning across zoomed-in pixels
                let offset_x = if x < 0 {
                    x + (crop_x as f32 * scale).round() as i32
                } else {
                    x
                };
                let offset_y = if y < 0 {
                    y + (crop_y as f32 * scale).round() as i32
                } else {
                    y
                };

                // How much of the frame is available from the draw origin to the right/bottom edge
                let visible_frame_w = frame_width - offset_x;
                let visible_frame_h = frame_height - offset_y;

                // Source pixels needed to cover the visible frame, clamped to image bounds
                let src_w =
                    ((visible_frame_w as f32 / scale).ceil() as i32).min(image.width - crop_x);
                let src_h =
                    ((visible_frame_h as f32 / scale).ceil() as i32).min(image.height - crop_y);

                if src_w <= 0 || src_h <= 0 || visible_frame_w <= 0 || visible_frame_h <= 0 {
                    return;
                }

                // Destination size must match the exact scaled dimensions of `src_w` x `src_h`
                let dst_w = (src_w as f32 * scale).round().max(1.0) as i32;
                let dst_h = (src_h as f32 * scale).round().max(1.0) as i32;

                // Always apply the crop box whenever the image is panned or larger than the frame
                let is_full_image =
                    crop_x == 0 && crop_y == 0 && src_w == image.width && src_h == image.height;

                let crop = if is_full_image {
                    None
                } else {
                    Some(fir::CropBox {
                        left: crop_x as f64,
                        top: crop_y as f64,
                        width: src_w as f64,
                        height: src_h as f64,
                    })
                };

                resize_with_hamming(
                    resizer,
                    dst_buf,
                    &image.raw_data,
                    image.width as u32,
                    image.height as u32,
                    crop,
                    dst_w as u32,
                    dst_h as u32,
                    image.depth,
                )
                .map(|rgb| (rgb, dst_w, dst_h, offset_x, offset_y))
            };

            if let Some((mut rgb, dst_w, dst_h, offset_x, offset_y)) = hammed_rgb {
                let draw_x = frame_x + offset_x;
                let draw_y = frame_y + offset_y;

                rgb.draw(draw_x, draw_y, dst_w, dst_h);

                draw_state.cached = Some(CachedRender {
                    zoom_level,
                    x,
                    y,
                    offset_x,
                    offset_y,
                    dst_w,
                    dst_h,
                    scaled_img: rgb,
                });
            }
        });

        let mut mouse_coords = (0, 0);
        let event_state_source = state.clone();
        frame.handle(move |f, ev| match ev {
            Event::MouseWheel => {
                if !is_right_mouse_held() {
                    return false;
                }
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

                let old_scale = event_state.current_scale(img_width);
                event_state.zoom_level = new_zoom_level;
                event_state.cached = None;
                let new_scale = event_state.current_scale(img_width);

                // TODO: Consider zooming at mouse instead of center of image?
                let dx: i32 = ((img_width as f32 * new_scale) - (img_width as f32 * old_scale))
                    .round() as i32;
                let dy: i32 = ((img_height as f32 * new_scale) - (img_height as f32 * old_scale))
                    .round() as i32;

                event_state.x -= dx / 2;
                event_state.y -= dy / 2;

                bound_image_state(&mut event_state, f);

                drop(event_state);
                app::redraw();
                true
            }

            Event::Push => {
                if app::event_mouse_button() == MouseButton::Right {
                    mouse_coords = app::event_coords();
                    return true;
                }
                if app::event_mouse_button() != MouseButton::Left {
                    return false;
                }

                let Ok(cb) = event_state_source
                    .try_borrow_mut()
                    .map(|mut st| st.on_click.take())
                else {
                    return false;
                };

                let Some(mut f) = cb else {
                    return false;
                };

                f();

                let mut st = event_state_source.borrow_mut();
                if st.on_click.is_none() {
                    st.on_click = Some(f);
                }
                true
            }

            Event::Drag => {
                if !is_right_mouse_held() {
                    return false;
                }
                let new_mouse_coords = app::event_coords();
                let (dx, dy) = (
                    new_mouse_coords.0 - mouse_coords.0,
                    new_mouse_coords.1 - mouse_coords.1,
                );
                mouse_coords = new_mouse_coords;

                let mut event_state = event_state_source.borrow_mut();

                event_state.x += dx;
                event_state.y += dy;

                bound_image_state(&mut event_state, f);

                drop(event_state);
                app::redraw();
                true
            }
            _ => false,
        });

        Self {
            frame,
            state,
            generation,
            image_load_timeout: Rc::new(Cell::new(None)),
        }
    }

    pub fn set_on_click<F: FnMut() + 'static>(&mut self, cb: F) {
        self.state.borrow_mut().on_click = Some(Box::new(cb));
    }

    /// Cancels any pending scheduled load that hasn't started yet.
    pub fn cancel_pending(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));

        if let Some(handle) = self.image_load_timeout.take() {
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
        let timeout_ref = self.image_load_timeout.clone();

        let frame_x = self.frame.x();
        let frame_y = self.frame.y();
        let frame_width = self.frame.w();
        let frame_height = self.frame.h();

        let handle = app::add_timeout3(0.002, move |_| {
            let start = std::time::Instant::now();
            if gen_ref.get() != expected_gen {
                return;
            }

            timeout_ref.set(None);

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

            if let Ok(mut st) = state_ref.try_borrow_mut() {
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
                st.x = frame_x + (frame_width / 2) - (display_width / 2);
                st.y = frame_y + (frame_height / 2) - (display_height / 2);
                st.cached = None;
            } else {
                piv_logger::warning!("Failed to borrow state, can't update image");
            }

            app::redraw();
            // Temp flush for timing
            app::flush();
            println!("Total time: {:?}", start.elapsed());
        });

        self.image_load_timeout.set(Some(handle));
    }
}

impl ImageState {
    fn current_scale(&self, img_width: i32) -> f32 {
        (self.display_width as f32 / img_width as f32) * get_zoom_factor(self.zoom_level)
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

fn bound_image_state(image_state: &mut RefMut<ImageState>, f: &Frame) {
    let Some(image) = &image_state.image else {
        return;
    };

    let frame_width = f.w();
    let frame_height = f.h();

    // Always compute exact scaled size for the current zoom level
    let scale = image_state.current_scale(image.width);
    let display_width = (image.width as f32 * scale).round() as i32;
    let display_height = (image.height as f32 * scale).round() as i32;

    // Account for 1 source pixel of floor/ceil rounding slack on the negative edges
    let slack = scale.ceil() as i32;

    let min_x = -display_width - slack;
    let max_x = frame_width;

    let min_y = -display_height - slack;
    let max_y = frame_height;

    image_state.x = image_state.x.clamp(min_x, max_x);
    image_state.y = image_state.y.clamp(min_y, max_y);
}

fn resize_with_hamming(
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

    let src_image = ImageRef::new(full_w, full_h, src_data, pixel_type).ok()?;
    let mut dst_image =
        Image::from_slice_u8(dst_w, dst_h, dst_buf.as_mut_slice(), pixel_type).ok()?;

    // #2: Zero-copy crop directly from full image buffer when zoomed in
    let mut options =
        fir::ResizeOptions::new().resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Hamming));
    if let Some(crop_box) = crop {
        options = options.crop(crop_box.left, crop_box.top, crop_box.width, crop_box.height);
    }

    resizer.resize(&src_image, &mut dst_image, &options).ok()?;

    RgbImage::new(dst_buf, dst_w as i32, dst_h as i32, depth).ok()
}
