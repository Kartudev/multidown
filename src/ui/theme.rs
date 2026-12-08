//! Papel, tinta y un solo acento.

use iced::theme::Palette;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Font, Theme, color, font};

use super::App;

pub const TEXT: Font = Font::with_name("Segoe UI");
pub const BOLD: Font = Font { weight: font::Weight::Bold, ..TEXT };
pub const MONO: Font = Font::with_name("Consolas");

pub fn of(app: &App) -> Theme {
    let palette = if app.dark {
        Palette {
            background: color!(0x171614),
            text: color!(0xEAE6DC),
            primary: color!(0xEE6C45),
            success: color!(0x8FB573),
            warning: color!(0xD9A441),
            danger: color!(0xE5634D),
        }
    } else {
        Palette {
            background: color!(0xF4F1EA),
            text: color!(0x1B1A17),
            primary: color!(0xC23B1A),
            success: color!(0x3F6B2A),
            warning: color!(0x8A5A00),
            danger: color!(0xA8261A),
        }
    };
    Theme::custom("multidown".to_owned(), palette)
}

/// Tinta rebajada, para lo secundario.
pub fn faded(theme: &Theme, alpha: f32) -> Color {
    Color { a: alpha, ..theme.palette().text }
}

fn square(color: Color, width: f32) -> Border {
    Border { color, width, radius: 2.0.into() }
}

/// Fila de opción: plana hasta que se pasa por encima, entonces se invierte.
pub fn option(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.palette();
    let (background, text_color) = match status {
        button::Status::Hovered => (Some(palette.text), palette.background),
        button::Status::Pressed => (Some(palette.primary), palette.background),
        button::Status::Active => (None, palette.text),
        button::Status::Disabled => (None, faded(theme, 0.35)),
    };
    button::Style {
        background: background.map(Background::Color),
        text_color,
        border: square(Color::TRANSPARENT, 0.0),
        ..button::Style::default()
    }
}

/// Botón con borde, para las acciones sueltas.
pub fn outline(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = option(theme, status);
    style.border = square(faded(theme, 0.5), 1.0);
    style
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.palette();
    let edge = match status {
        text_input::Status::Focused { .. } => palette.primary,
        _ => palette.text,
    };
    text_input::Style {
        background: Background::Color(palette.background),
        border: square(edge, 2.0),
        icon: palette.text,
        placeholder: faded(theme, 0.45),
        value: palette.text,
        selection: Color { a: 0.25, ..palette.primary },
    }
}

pub fn frame(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(faded(theme, 0.07))),
        border: square(faded(theme, 0.18), 1.0),
        ..container::Style::default()
    }
}
