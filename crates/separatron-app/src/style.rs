//! Spacing, colors, and widget styles shared by the screens. Spacing is on a 4 pt grid, like the Mac
//! app's `Space`; colors come from the theme, except one per track kind so lanes read at a glance.

use iced::widget::{button, container, pick_list, text};
use iced::{Background, Border, Color, Theme};
use separatron_core::StemKind;

/// The 4 pt grid.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
    pub const SECTION: f32 = 32.0;
}

/// Corner radii.
pub mod radius {
    pub const SMALL: f32 = 4.0;
    pub const MEDIUM: f32 = 8.0;
    pub const LARGE: f32 = 12.0;
}

/// Text sizes.
pub mod size {
    pub const CAPTION: f32 = 11.0;
    pub const CALLOUT: f32 = 13.0;
    pub const HEADLINE: f32 = 16.0;
    pub const TITLE: f32 = 20.0;
    pub const LARGE_TITLE: f32 = 26.0;
}

/// Widths of the window's columns.
pub mod width {
    pub const SIDEBAR: f32 = 200.0;
    pub const SONG_LIST: f32 = 260.0;
    pub const INSPECTOR: f32 = 260.0;
    pub const DIALOG: f32 = 480.0;
}

/// The color of a track's waveform: one family per instrument group (Apple's system colors).
pub fn stem_color(kind: StemKind) -> Color {
    use StemKind::*;
    match kind {
        Vocals | LeadVocals => Color::from_rgb8(255, 45, 85),
        BackingVocals => Color::from_rgb8(175, 82, 222),
        Instrumental => Color::from_rgb8(0, 122, 255),
        Drums | Kick | Snare | Toms => Color::from_rgb8(255, 149, 0),
        Hihat | Ride | Crash => Color::from_rgb8(255, 204, 0),
        Bass => Color::from_rgb8(88, 86, 214),
        Guitar => Color::from_rgb8(52, 199, 89),
        Piano => Color::from_rgb8(48, 176, 199),
        Other => Color::from_rgb8(142, 142, 147),
    }
}

/// The theme's text color, faded: secondary information.
pub fn secondary_color(theme: &Theme) -> Color {
    theme.palette().text.scale_alpha(0.6)
}

pub fn secondary_text(theme: &Theme) -> text::Style {
    text::Style { color: Some(secondary_color(theme)) }
}

/// The sidebar: a slightly different background from the content.
pub fn sidebar(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color.scale_alpha(0.35))),
        ..Default::default()
    }
}

/// A bar above or below the content (the transport bar, the list header).
pub fn bar(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color.scale_alpha(0.5))),
        ..Default::default()
    }
}

/// A dialog over the dimmed window.
pub fn dialog(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        border: Border { color: palette.background.strong.color, width: 1.0, radius: radius::LARGE.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.3),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

/// The dimmed window behind a dialog.
pub fn backdrop(_theme: &Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::BLACK.scale_alpha(0.35))), ..Default::default() }
}

/// A page of paper in a preview: its own white, whatever the theme.
pub fn page(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.25),
            offset: iced::Vector::new(0.0, 1.0),
            blur_radius: 4.0,
        },
        ..Default::default()
    }
}

/// The ground under the pages of a preview.
pub fn preview_ground(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style { background: Some(Background::Color(palette.background.weak.color)), ..Default::default() }
}

/// A grouped box, like a Form section.
pub fn group(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color.scale_alpha(0.4))),
        border: Border {
            color: palette.background.strong.color.scale_alpha(0.5),
            width: 1.0,
            radius: radius::MEDIUM.into(),
        },
        ..Default::default()
    }
}

/// A row of a list (sidebar, songs): plain, highlighted on hover, filled with the accent when chosen.
pub fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.extended_palette();
        let background = if selected {
            Some(Background::Color(palette.primary.base.color))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(palette.background.strong.color.scale_alpha(0.5)))
        } else {
            None
        };
        button::Style {
            background,
            text_color: if selected { palette.primary.base.text } else { palette.background.base.text },
            border: Border { radius: radius::SMALL.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

/// A toolbar button: no fill until hovered, dimmed when it can't be pressed.
pub fn toolbar(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let base = button::Style {
        background: None,
        text_color: palette.background.base.text,
        border: Border { radius: radius::SMALL.into(), ..Default::default() },
        ..Default::default()
    };
    match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(palette.background.strong.color.scale_alpha(0.6))),
            ..base
        },
        button::Status::Disabled => button::Style { text_color: base.text_color.scale_alpha(0.35), ..base },
        button::Status::Active => base,
    }
}

/// A toggle shown as a button (Solo, Loop, Info): filled with the accent when on, outlined when off.
pub fn toggle_button(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        if on {
            return button::primary(theme, status);
        }
        let palette = theme.extended_palette();
        let mut style = toolbar(theme, status);
        style.border = Border { color: palette.background.strong.color, width: 1.0, radius: radius::SMALL.into() };
        style
    }
}

/// A chord in the lyrics editor: on a light fill, outlined while it is open.
pub fn chip(theme: &Theme, status: button::Status, open: bool) -> button::Style {
    let palette = theme.extended_palette();
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => palette.background.strong.color,
        _ => palette.background.weak.color,
    };
    button::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: if open { palette.primary.base.color } else { Color::TRANSPARENT },
            width: if open { 2.0 } else { 0.0 },
            radius: radius::SMALL.into(),
        },
        ..Default::default()
    }
}

/// The text of a chosen row, or of a plain one.
pub fn row_text(selected: bool) -> impl Fn(&Theme) -> text::Style {
    move |theme| {
        if selected {
            text::Style { color: Some(theme.extended_palette().primary.base.text) }
        } else {
            text::Style::default()
        }
    }
}

/// Secondary text in a row, readable on the accent fill when the row is chosen.
pub fn row_secondary(selected: bool) -> impl Fn(&Theme) -> text::Style {
    move |theme| {
        if selected {
            text::Style { color: Some(theme.extended_palette().primary.base.text.scale_alpha(0.8)) }
        } else {
            secondary_text(theme)
        }
    }
}

/// A menu in a toolbar: reads like a button, not like a field.
pub fn menu(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, pick_list::Status::Hovered | pick_list::Status::Opened { .. });
    pick_list::Style {
        text_color: palette.background.base.text,
        placeholder_color: palette.background.base.text,
        handle_color: secondary_color(theme),
        background: Background::Color(if hovered {
            palette.background.strong.color.scale_alpha(0.6)
        } else {
            palette.background.weak.color.scale_alpha(0.6)
        }),
        border: Border {
            radius: radius::SMALL.into(),
            width: 1.0,
            color: palette.background.strong.color.scale_alpha(0.6),
        },
    }
}
