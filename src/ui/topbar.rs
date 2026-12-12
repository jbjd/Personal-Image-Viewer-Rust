use fltk::app;
use fltk::button::Button;
use fltk::enums::{Color, ColorDepth, Damage, Event, FrameType};
use fltk::frame::Frame;
use fltk::group::Group;
use fltk::image::RgbImage;
use fltk::prelude::*;

#[derive(Clone)]
pub struct Topbar {
    group: Group,
    #[allow(dead_code)]
    exit_button: Button,
    #[allow(dead_code)]
    minify_button: Button,
}

impl Topbar {
    pub fn new(parent_width: i32, icon_height: i32) -> Self {
        let mut group = Group::new(0, 0, parent_width, icon_height, None);
        group.set_frame(FrameType::NoBox);
        group.hide();

        let mut background = Frame::new(0, 0, parent_width, icon_height, None);

        const BACKGROUND_RGBA: [u8; 4] = [60, 60, 60, 170];
        let mut cached_background_image: Option<(i32, i32, RgbImage)> = None;

        background.draw(move |f| {
            let (w, h) = (f.w(), f.h());

            if cached_background_image.is_none() {
                if let Ok(mut img) = RgbImage::new(&BACKGROUND_RGBA, 1, 1, ColorDepth::Rgba8) {
                    let background_width = w - icon_height - icon_height;
                    img.scale(background_width, h, false, true);
                    cached_background_image = Some((background_width, h, img));
                }
            }

            if let Some((_, _, tint)) = &mut cached_background_image {
                tint.draw(f.x(), f.y(), w, h);
            }
        });

        background.handle(|_, ev| match ev {
            Event::Push => true, // Absorb click
            _ => false,
        });

        let exit_button_x = parent_width - icon_height;
        let minify_button_x = exit_button_x - icon_height;

        let exit_button = Self::make_hover_button(exit_button_x, icon_height, |_| app::quit());
        let minify_button = Self::make_hover_button(minify_button_x, icon_height, |b| {
            b.window().map(|mut w| w.iconize());
        });

        group.end();

        Self {
            group,
            exit_button,
            minify_button,
        }
    }

    pub fn show(&mut self) {
        self.group.show();
        if let Some(mut w) = self.group.window() {
            w.set_damage_area(Damage::All, 0, 0, self.group.w(), self.group.h());
        }
    }

    pub fn hide(&mut self) {
        self.group.hide();
        if let Some(mut w) = self.group.window() {
            w.set_damage_area(Damage::All, 0, 0, self.group.w(), self.group.h());
        }
    }

    pub fn toggle_visibility(&mut self) {
        if self.group.visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    //     fn set_callback<F>(&mut self, mut cb: F)
    // where
    //     F: FnMut(&mut Self) + 'static,
    // TODO: Refactor into icon factory, these are placeholder
    fn make_hover_button<F: FnMut(&mut Button) + 'static>(x: i32, size: i32, cb: F) -> Button {
        let normal_color = Color::from_rgb(75, 85, 99);
        let hover_color = Color::from_rgb(59, 130, 246);

        let mut button = Button::new(x, 0, size, size, None);
        button.set_frame(FrameType::FlatBox);
        button.set_color(normal_color);
        button.clear_visible_focus();

        button.handle(move |b, event| match event {
            Event::Enter => {
                b.set_color(hover_color);
                if let Some(mut w) = b.window() {
                    w.set_damage_area(Damage::All, 0, 0, w.w(), b.h());
                }
                true
            }
            Event::Leave => {
                b.set_color(normal_color);
                if let Some(mut w) = b.window() {
                    w.set_damage_area(Damage::All, 0, 0, w.w(), b.h());
                }
                true
            }
            _ => false,
        });

        button.set_callback(cb);
        button
    }

    // pub fn widget(&mut self) -> &mut Group {
    //     &mut self.group
    // }
}
