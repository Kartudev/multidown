//! Blanco o pizarra, cobalto para el vídeo y verde mar para el audio.

use iced::theme::Palette;
use iced::widget::{button, container, progress_bar, text_input};
use iced::{Background, Border, Color, Font, Theme, color};

use super::App;

/// Texto corriente.
#[cfg(windows)]
pub const TEXT: Font = Font::with_name("Segoe UI");
#[cfg(not(windows))]
pub const TEXT: Font = Font::DEFAULT;
/// Nombre, títulos y calidades: la letra de señalización que trae Windows.
#[cfg(windows)]
pub const SIGN: Font = Font::with_name("Bahnschrift");
#[cfg(not(windows))]
pub const SIGN: Font = Font::DEFAULT;

pub fn of(app: &App) -> Theme {
    let palette = if app.dark {
        Palette {
            background: color!(0x1C1F29),
            text: color!(0xECEEF5),
            primary: color!(0x7D90FF),
            success: color!(0x45C2A8),
            warning: color!(0xE0B04A),
            danger: color!(0xFF8577),
        }
    } else {
        Palette {
            background: color!(0xFFFFFF),
            text: color!(0x171A24),
            primary: color!(0x2B44D9),
            success: color!(0x0B7F6A),
            warning: color!(0x8A5A00),
            danger: color!(0xB3261E),
        }
    };
    Theme::custom("multidown".to_owned(), palette)
}

/// Tinta rebajada, para lo secundario.
pub fn faded(theme: &Theme, alpha: f32) -> Color {
    Color { a: alpha, ..theme.palette().text }
}

fn rounded(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: radius.into() }
}

/// Texto legible sobre un relleno de acento.
fn on_accent(theme: &Theme) -> Color {
    theme.palette().background
}

/// Pieza pulsable: un bloque suave que se llena de cobalto al pasar por encima.
pub fn block(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.palette();
    let (background, text_color) = match status {
        button::Status::Hovered => (palette.primary, on_accent(theme)),
        button::Status::Pressed => (palette.text, on_accent(theme)),
        button::Status::Active => (faded(theme, 0.055), palette.text),
        button::Status::Disabled => (faded(theme, 0.03), faded(theme, 0.35)),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: rounded(Color::TRANSPARENT, 0.0, 6.0),
        ..button::Style::default()
    }
}

/// La acción principal de una pantalla.
pub fn main_action(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = block(theme, status);
    if status == button::Status::Active {
        style.background = Some(Background::Color(theme.palette().primary));
        style.text_color = on_accent(theme);
    } else if status == button::Status::Hovered {
        style.background = Some(Background::Color(theme.palette().text));
    }
    style
}

/// Acción secundaria: solo texto en cobalto.
pub fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: hovered.then(|| Background::Color(faded(theme, 0.08))),
        text_color: theme.palette().primary,
        border: rounded(Color::TRANSPARENT, 0.0, 6.0),
        ..button::Style::default()
    }
}

/// Casilla de la galería.
pub fn tile(theme: &Theme, status: button::Status) -> button::Style {
    let edge = match status {
        button::Status::Hovered | button::Status::Pressed => theme.palette().primary,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: None,
        text_color: theme.palette().text,
        border: rounded(edge, 3.0, 8.0),
        ..button::Style::default()
    }
}

pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.palette();
    let edge = match status {
        text_input::Status::Focused { .. } => palette.primary,
        _ => faded(theme, 0.22),
    };
    text_input::Style {
        background: Background::Color(palette.background),
        border: rounded(edge, 2.0, 8.0),
        icon: palette.text,
        placeholder: faded(theme, 0.45),
        value: palette.text,
        selection: Color { a: 0.22, ..palette.primary },
    }
}

pub fn surface(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(faded(theme, 0.055))),
        border: rounded(Color::TRANSPARENT, 0.0, 8.0),
        ..container::Style::default()
    }
}

/// Barra de peso detrás de una opción.
pub fn weight(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color { a: 0.16, ..color })),
        border: rounded(Color::TRANSPARENT, 0.0, 6.0),
        ..container::Style::default()
    }
}

pub fn fill(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        border: rounded(Color::TRANSPARENT, 0.0, 2.0),
        ..container::Style::default()
    }
}

pub fn progress(theme: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(faded(theme, 0.1)),
        bar: Background::Color(theme.palette().primary),
        border: rounded(Color::TRANSPARENT, 0.0, 3.0),
    }
}
