use fltk::app;
use fltk::enums::Shortcut;
use fltk::prelude::{GroupExt, WidgetBase, WindowExt};
use fltk::window::Window;

pub fn setup_window(x: i32, y: i32, width: i32, height: i32, title: &str) -> Window {
    let mut window = Window::new(x, y, width, height, title);

    const ICON_BYTES: &[u8] = include_bytes!("../../icon/icon.png");
    if let Ok(icon) = fltk::image::PngImage::from_data(ICON_BYTES) {
        window.set_icon(Some(icon));
    }

    window.make_resizable(true);
    window.fullscreen(true);

    window
}

pub fn get_active_screen_num() -> i32 {
    let (mx, my) = app::get_mouse();
    app::screen_num(mx, my)
}

pub fn is_right_mouse_held() -> bool {
    app::event_state().contains(Shortcut::Button3)
}
