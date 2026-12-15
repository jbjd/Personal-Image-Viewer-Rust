use fltk::app;
use fltk::button::Button;
use fltk::enums::{Color, Event, FrameType};
use fltk::frame::Frame;
use fltk::group::Group;
use fltk::image::SvgImage;
use fltk::prelude::*;

use crate::ui::icon_factory;

const DEFAULT_ICON_COLOR: Color = Color::from_rgb(100, 104, 102);
const DEFAULT_ICON_HOVERED_COLOR: Color = Color::from_rgb(95, 92, 88);
const DEFAULT_EXIT_ICON_COLOR: Color = Color::from_rgb(190, 40, 40);
const DEFAULT_EXIT_ICON_HOVERED_COLOR: Color = Color::from_rgb(180, 25, 20);

#[derive(Clone)]
pub struct Topbar {
    group: Group,
    #[allow(dead_code)]
    exit_button: Button,
    #[allow(dead_code)]
    minify_button: Button,
}

impl Topbar {
    pub fn new(parent_width: i32, icon_size: i32) -> Self {
        let mut group = Group::new(0, 0, parent_width, icon_size, None);
        group.set_frame(FrameType::NoBox);
        group.hide();

        let mut background = Frame::new(0, 0, parent_width, icon_size, None);

        let mut background_image = icon_factory::create_topbar_image(parent_width, icon_size);

        background.draw(move |f| {
            let (w, h) = (f.w(), f.h());

            background_image.draw(f.x(), f.y(), w, h);
        });

        background.handle(|_, ev| match ev {
            Event::Push => true, // Absorb click
            _ => false,
        });

        let exit_button_x = parent_width - icon_size;
        let minify_button_x = exit_button_x - icon_size;

        let exit_button = Self::create_hover_button(
            exit_button_x,
            icon_size,
            DEFAULT_EXIT_ICON_COLOR,
            DEFAULT_EXIT_ICON_HOVERED_COLOR,
            None,
            |_| app::quit(),
        );
        let minify_button = Self::create_hover_button(
            minify_button_x,
            icon_size,
            DEFAULT_ICON_COLOR,
            DEFAULT_ICON_HOVERED_COLOR,
            Some(icon_factory::create_minimize_icon()),
            |b| {
                if let Some(mut w) = b.window() {
                    w.iconize();
                }
            },
        );

        group.end();

        Self {
            group,
            exit_button,
            minify_button,
        }
    }

    pub fn show(&mut self) {
        self.group.show();
        self.group.set_damage(true);
    }

    pub fn hide(&mut self) {
        self.group.hide();
        self.group.set_damage(true);
    }

    pub fn toggle_visibility(&mut self) {
        if self.group.visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    fn create_hover_button<F: FnMut(&mut Button) + 'static>(
        x: i32,
        icon_size: i32,
        default_rgb: Color,
        hovered_rgb: Color,
        svg: Option<SvgImage>,
        cb: F,
    ) -> Button {
        let mut button = Button::new(x, 0, icon_size, icon_size, None);
        button.set_frame(FrameType::FlatBox);
        button.set_color(default_rgb);
        button.set_selection_color(hovered_rgb);
        button.set_image(svg);
        button.clear_visible_focus();
        button.set_callback(cb);

        button.handle(move |b, event| match event {
            Event::Enter => {
                b.set_color(hovered_rgb);
                b.set_damage(true);
                true
            }
            Event::Leave => {
                b.set_color(default_rgb);
                b.set_damage(true);
                true
            }
            _ => false,
        });

        button
    }
}
