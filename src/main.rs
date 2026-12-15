use std::path::Path;

use fltk::app;
use fltk::enums::{Event, Key};
use fltk::image::RgbScaling;
use fltk::prelude::*;
use fltk::window::Window;

use crate::ui::elements::topbar::Topbar;
use crate::ui::elements::zoom_image::ZoomImageElement;
use crate::utils::{fltk_ext, piv_logger};

mod constants;
mod hooks;
mod image_ext;
mod os;
mod ui;
mod utils;

fn main() {
    hooks::setup_panic_hook();

    let args: Vec<String> = std::env::args().collect();

    if args.len() < 2 {
        return;
    }

    #[cfg(feature = "piv_logging")]
    utils::piv_logger::init_logger().unwrap();

    let app = app::App::default();

    // TODO: Use nearest for images with few colors?
    fltk::image::Image::set_scaling_algorithm(RgbScaling::Bilinear);

    for s in 0..app::screen_count() {
        app::set_screen_scale(s, 1.0);
    }
    let (screen_x, screen_y, screen_width, screen_height) =
        app::screen_xywh(fltk_ext::get_active_screen_num());

    let mut window: Window = fltk_ext::setup_window(
        screen_x,
        screen_y,
        screen_width,
        screen_height,
        "Personal Image Viewer",
    );

    piv_logger::info!(
        "Found screen dimensions: {}x{}",
        screen_width,
        screen_height
    );

    let mut image_element = ZoomImageElement::new();

    let icon_size: i32 = ui::utils::normalize_height(32, screen_height);
    let topbar_element = Topbar::new(screen_width, icon_size);

    let mut topbar_for_click = topbar_element.clone();
    image_element.set_on_click(move || {
        topbar_for_click.toggle_visibility();
    });

    window.end();
    window.show();

    app::flush();

    let path_to_first_image: &String = &args[1];
    piv_logger::info!("Input image file: {:?}", path_to_first_image);

    // TODO: See if synchronous load can be done here
    // This was done cause originally a sync load was freezing before black screen showed
    image_element.load_after_timeout(path_to_first_image, true);

    // TODO: Refactor some of the logic out of main
    let dir: &Path = Path::new(path_to_first_image).parent().unwrap();
    piv_logger::info!("Checking for image files in: {:?}", dir);
    let files = os::get_files_in_folder(dir);
    piv_logger::info!("Found {} files", files.len());

    window.handle(|_w, event| match event {
        Event::KeyDown => match app::event_key() {
            Key::Escape => {
                fltk::app::quit();
                true
            }
            _ => false,
        },
        _ => false,
    });

    app.run().unwrap();
}
