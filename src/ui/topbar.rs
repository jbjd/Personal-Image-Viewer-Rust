use fltk::button::Button;
use fltk::enums::{Color, ColorDepth, Event, FrameType};
use fltk::frame::Frame;
use fltk::group::Group;
use fltk::image::RgbImage;
use fltk::prelude::*;

// TODO: Cleanup ai generated file

pub struct Topbar {
    #[allow(dead_code)]
    btn1: Button,
    #[allow(dead_code)]
    btn2: Button,
}

impl Topbar {
    pub fn new(parent_width: i32, icon_height: i32) -> Self {
        let mut group = Group::new(0, 0, parent_width, icon_height, None);
        group.set_frame(FrameType::NoBox);

        let mut background = Frame::new(0, 0, parent_width, icon_height, None);
        // TODO: Update this color
        let tint_pixel = [40, 40, 40, 160];

        background.draw(move |f| {
            if let Ok(mut tint) = RgbImage::new(&tint_pixel, 1, 1, ColorDepth::Rgba8) {
                tint.scale(f.w(), f.h(), false, true);
                tint.draw(f.x(), f.y(), f.w(), f.h());
            }
        });

        let btn2_x = parent_width - icon_height;
        let btn1_x = btn2_x - icon_height;

        let btn1 = Self::make_hover_button(btn1_x, icon_height);
        let btn2 = Self::make_hover_button(btn2_x, icon_height);

        group.end();

        Self { btn1, btn2 }
    }

    // TODO: Refactor into icon factory, these are placeholder
    fn make_hover_button(x: i32, size: i32) -> Button {
        let normal_color = Color::from_rgb(75, 85, 99);
        let hover_color = Color::from_rgb(59, 130, 246);

        let mut btn = Button::new(x, 0, size, size, None);
        btn.set_frame(FrameType::FlatBox);
        btn.set_color(normal_color);
        btn.set_label_color(Color::White);
        btn.clear_visible_focus();

        btn.handle(move |b, ev| match ev {
            Event::Enter => {
                b.set_color(hover_color);
                if let Some(mut w) = b.window() {
                    w.redraw();
                }
                true
            }
            Event::Leave => {
                b.set_color(normal_color);
                if let Some(mut w) = b.window() {
                    w.redraw();
                }
                true
            }
            _ => false,
        });

        btn.set_callback(|_| {});
        btn
    }

    // pub fn widget(&mut self) -> &mut Group {
    //     &mut self.group
    // }
}
