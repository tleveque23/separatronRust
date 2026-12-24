//! Spacing, colors, and widget styles shared by the screens. Spacing is on a 4 pt grid, like the Mac
//! app's `Space`; colors come from the theme, except one per track kind so lanes read at a glance.
//!
//! The theme is the Mac app's look: macOS's grays and system colors in light and dark, the accent of
//! Settings > Appearance (the Mac's blue for System), Inter for the text (bundled, the closest to SF Pro),
//! rounded controls that fill on hover.

use iced::theme::palette::{self, Extended, Pair};
use iced::widget::{button, container, pick_list, scrollable, slider as slider_widget, text, text_input, toggler};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, font};
use separatron_core::StemKind;

/// The text of the whole app: Inter, bundled, so it reads the same on Windows, Linux and the Mac.
pub const FONT: Font = Font::with_name("Inter");

/// Inter's faces: regular, medium, semibold and bold (OFL, `fonts/`).
pub const FONT_FACES: [&[u8]; 4] = [
    include_bytes!("../fonts/Inter-Regular.otf"),
    include_bytes!("../fonts/Inter-Medium.otf"),
    include_bytes!("../fonts/Inter-SemiBold.otf"),
    include_bytes!("../fonts/Inter-Bold.otf"),
];

/// The size of body text, as the Mac's 13 pt.
pub const BODY: f32 = 13.0;

/// macOS's system blue, the accent when Settings > Appearance says System.
pub const SYSTEM_BLUE: (Color, Color) = (Color::from_rgb8(0, 122, 255), Color::from_rgb8(10, 132, 255));

const fn gray(value: u8) -> Color {
    Color::from_rgb8(value, value, value)
}

/// The app's theme: macOS's window, control and label colors, with the accent.
pub fn theme(dark: bool, accent: Option<Color>) -> Theme {
    let accent = accent.unwrap_or(if dark { SYSTEM_BLUE.1 } else { SYSTEM_BLUE.0 });
    let colors = if dark {
        palette::Palette {
            background: gray(30),
            text: Color::from_rgba8(255, 255, 255, 0.88),
            primary: accent,
            success: Color::from_rgb8(48, 209, 88),
            warning: Color::from_rgb8(255, 159, 10),
            danger: Color::from_rgb8(255, 69, 58),
        }
    } else {
        palette::Palette {
            background: Color::WHITE,
            text: Color::from_rgba8(0, 0, 0, 0.85),
            primary: accent,
            success: Color::from_rgb8(52, 199, 89),
            warning: Color::from_rgb8(255, 149, 0),
            danger: Color::from_rgb8(255, 59, 48),
        }
    };
    let name = if dark { "Separatron Dark" } else { "Separatron Light" };
    Theme::custom_with_fn(name, colors, move |colors| {
        let mut extended = Extended::generate(colors);
        let text = colors.text;
        let pair = |color: Color| Pair { color, text };
        // From the window's color to the strongest separator, as macOS's grays.
        let grays: [u8; 8] =
            if dark { [30, 34, 40, 44, 58, 72, 84, 142] } else { [255, 250, 245, 240, 229, 209, 199, 142] };
        extended.background = palette::Background {
            base: pair(gray(grays[0])),
            weakest: pair(gray(grays[1])),
            weaker: pair(gray(grays[2])),
            weak: pair(gray(grays[3])),
            neutral: pair(gray(grays[4])),
            strong: pair(gray(grays[5])),
            stronger: pair(gray(grays[6])),
            strongest: pair(gray(grays[7])),
        };
        // A push button: white on a light window, a lighter gray on a dark one.
        let control = if dark { Color::from_rgb8(101, 101, 106) } else { Color::WHITE };
        extended.secondary = palette::Secondary {
            base: pair(control),
            weak: pair(gray(grays[3])),
            strong: pair(if dark { Color::from_rgb8(118, 118, 124) } else { gray(242) }),
        };
        let on_accent = on_accent(accent);
        extended.primary = palette::Primary {
            base: Pair { color: accent, text: on_accent },
            weak: Pair { color: accent.scale_alpha(0.15), text: accent_text_for(accent, dark) },
            strong: Pair { color: shade(accent, if dark { 0.12 } else { -0.1 }), text: on_accent },
        };
        extended
    })
}

/// White on the accent, or dark ink on a bright one (yellow, mint, teal), as the Mac app's `onAccent`.
fn on_accent(accent: Color) -> Color {
    let luminance = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    if luminance > 0.6 { Color::from_rgb8(22, 22, 28) } else { Color::WHITE }
}

/// The accent lightened (amount > 0) or darkened.
fn shade(color: Color, amount: f32) -> Color {
    let target = if amount > 0.0 { 1.0 } else { 0.0 };
    let amount = amount.abs();
    let mix = |channel: f32| channel + (target - channel) * amount;
    Color { r: mix(color.r), g: mix(color.g), b: mix(color.b), a: color.a }
}

fn accent_text_for(accent: Color, dark: bool) -> Color {
    shade(accent, if dark { 0.3 } else { -0.15 })
}

/// Accent-colored text and symbols on a plain background, as the Mac app's `accentText`: a deeper
/// accent in light mode, a lighter one in dark mode, so both read.
pub fn accent_text(theme: &Theme) -> Color {
    theme.extended_palette().primary.weak.text
}

/// A hairline: separators and the outline of fields and buttons.
pub fn separator(theme: &Theme) -> Color {
    let palette = theme.extended_palette();
    if palette.is_dark { Color::WHITE.scale_alpha(0.12) } else { Color::BLACK.scale_alpha(0.12) }
}

fn control_shadow(theme: &Theme) -> Shadow {
    let alpha = if theme.extended_palette().is_dark { 0.0 } else { 0.08 };
    Shadow { color: Color::BLACK.scale_alpha(alpha), offset: Vector::new(0.0, 0.5), blur_radius: 1.0 }
}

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
    /// Buttons, fields and menus, as the Mac's regular controls.
    pub const CONTROL: f32 = 6.0;
}

/// Text sizes.
pub mod size {
    pub const CAPTION: f32 = 11.0;
    pub const CALLOUT: f32 = 12.0;
    pub const HEADLINE: f32 = 16.0;
    pub const TITLE: f32 = 20.0;
}

/// Widths of the window's columns.
pub mod width {
    pub const SIDEBAR: f32 = 200.0;
    pub const SONG_LIST: f32 = 260.0;
    pub const INSPECTOR: f32 = 260.0;
    pub const DIALOG: f32 = 480.0;
}

/// The medium weight of the app's font, for the words of the lyrics. Inter has its own medium face:
/// with the system's font, Windows has none (Arial and Segoe UI go from regular to semibold) and
/// cosmic-text took the first font of weight 500 it found, Marlett, whose letters are symbols.
pub fn medium() -> Font {
    Font { weight: font::Weight::Medium, ..FONT }
}

/// The semibold weight of the app's font.
pub fn semibold() -> Font {
    Font { weight: font::Weight::Semibold, ..FONT }
}

/// The bold weight of the app's font.
pub fn bold() -> Font {
    Font { weight: font::Weight::Bold, ..FONT }
}

/// A section's label in the chord grid: macOS's system colors, as the Mac app's `SectionKind.color`.
pub fn section_color(kind: separatron_core::SectionKind) -> Color {
    use separatron_core::SectionKind::*;
    match kind {
        Intro => Color::from_rgb8(142, 142, 147),
        Verse => Color::from_rgb8(0, 122, 255),
        PreChorus => Color::from_rgb8(48, 176, 199),
        Chorus => Color::from_rgb8(0, 199, 190),
        Bridge => Color::from_rgb8(255, 149, 0),
        Solo => Color::from_rgb8(175, 82, 222),
        Instrumental => Color::from_rgb8(50, 173, 230),
        Outro => Color::from_rgb8(88, 86, 214),
        Other => Color::from_rgb8(162, 132, 94),
    }
}

/// The color of a track's waveform: one family per instrument group (Apple's system colors), the same
/// as its track in an Audacity or SoundCraft export.
pub fn stem_color(kind: StemKind) -> Color {
    let [r, g, b] = separatron_core::daw_project::track_color(kind);
    Color::from_rgb8(r, g, b)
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
        background: Some(Background::Color(if palette.is_dark {
            Color::from_rgb8(40, 40, 46)
        } else {
            palette.background.weaker.color
        })),
        ..Default::default()
    }
}

/// A bar above or below the content (the transport bar, the list header).
pub fn bar(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style { background: Some(Background::Color(palette.background.weakest.color)), ..Default::default() }
}

/// A dialog over the dimmed window.
pub fn dialog(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        border: Border { color: separator(theme), width: 1.0, radius: radius::LARGE.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.3),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    }
}

/// The dimmed window behind a dialog.
pub fn backdrop(theme: &Theme) -> container::Style {
    let alpha = if theme.extended_palette().is_dark { 0.45 } else { 0.25 };
    container::Style { background: Some(Background::Color(Color::BLACK.scale_alpha(alpha))), ..Default::default() }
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
        background: Some(Background::Color(if palette.is_dark {
            palette.background.weak.color
        } else {
            palette.background.weaker.color
        })),
        border: Border { color: separator(theme), width: 1.0, radius: radius::MEDIUM.into() },
        ..Default::default()
    }
}

/// A row of a list (sidebar, songs): plain, a light gray on hover, a gray fill when chosen, as the
/// Mac's source lists.
pub fn list_row(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.extended_palette();
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if selected {
            Some(Background::Color(palette.background.neutral.color))
        } else if hovered {
            Some(Background::Color(palette.background.weak.color))
        } else {
            None
        };
        button::Style {
            background,
            text_color: palette.background.base.text,
            border: Border { radius: radius::MEDIUM.into(), ..Default::default() },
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
        border: Border { radius: radius::MEDIUM.into(), ..Default::default() },
        ..Default::default()
    };
    match status {
        button::Status::Hovered => {
            button::Style { background: Some(Background::Color(palette.background.weak.color)), ..base }
        }
        button::Status::Pressed => {
            button::Style { background: Some(Background::Color(palette.background.neutral.color)), ..base }
        }
        button::Status::Disabled => button::Style { text_color: base.text_color.scale_alpha(0.3), ..base },
        button::Status::Active => base,
    }
}

/// A push button, as the Mac's bordered buttons: a light fill with a hairline and a soft shadow.
pub fn secondary_button(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let fill = match status {
        button::Status::Pressed => palette.background.neutral.color,
        button::Status::Hovered => palette.secondary.strong.color,
        _ => palette.secondary.base.color,
    };
    let text_color = palette.background.base.text;
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: if status == button::Status::Disabled { text_color.scale_alpha(0.35) } else { text_color },
        border: Border { color: separator(theme), width: 1.0, radius: radius::CONTROL.into() },
        shadow: control_shadow(theme),
        ..Default::default()
    }
}

/// The default button of a sheet (Done, Separate, Export): filled with the accent.
pub fn primary_button(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => palette.primary.strong.color,
        _ => palette.primary.base.color,
    };
    let disabled = status == button::Status::Disabled;
    button::Style {
        background: Some(Background::Color(if disabled { fill.scale_alpha(0.4) } else { fill })),
        text_color: palette.primary.base.text.scale_alpha(if disabled { 0.7 } else { 1.0 }),
        border: Border { radius: radius::CONTROL.into(), ..Default::default() },
        shadow: control_shadow(theme),
        ..Default::default()
    }
}

/// A button that destroys (Delete, Revert): the system red.
pub fn danger_button(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => palette.danger.strong.color,
        _ => palette.danger.base.color,
    };
    let disabled = status == button::Status::Disabled;
    button::Style {
        background: Some(Background::Color(if disabled { fill.scale_alpha(0.4) } else { fill })),
        text_color: Color::WHITE,
        border: Border { radius: radius::CONTROL.into(), ..Default::default() },
        shadow: control_shadow(theme),
        ..Default::default()
    }
}

/// A small tinted button (All Off, All On): the accent on a light accent fill, as the Mac's
/// `.bordered` buttons with a tint.
pub fn tinted_button(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let accent = palette.primary.base.color;
    let alpha = match status {
        button::Status::Hovered => 0.2,
        button::Status::Pressed => 0.28,
        button::Status::Disabled => 0.06,
        button::Status::Active => 0.12,
    };
    let text_color = accent_text(theme);
    button::Style {
        background: Some(Background::Color(accent.scale_alpha(alpha))),
        text_color: if status == button::Status::Disabled { text_color.scale_alpha(0.4) } else { text_color },
        border: Border { radius: radius::CONTROL.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A toggle shown as a button (Solo): filled with the accent when on, tinted when off.
pub fn toggle_button(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| if on { primary_button(theme, status) } else { tinted_button(theme, status) }
}

/// An icon toggle (Loop, Chords, the inspector): the icon in the accent on a light accent fill while on.
pub fn icon_toggle(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = toolbar(theme, status);
        if on {
            let palette = theme.extended_palette();
            let accent = palette.primary.base.color;
            style.text_color = if status == button::Status::Disabled { accent.scale_alpha(0.35) } else { accent };
            let alpha = if matches!(status, button::Status::Hovered | button::Status::Pressed) { 0.24 } else { 0.14 };
            style.background = Some(Background::Color(accent.scale_alpha(alpha)));
        }
        style
    }
}

/// Play or pause: a circle filled with the accent.
pub fn play_button(theme: &Theme, status: button::Status, radius: f32) -> button::Style {
    let palette = theme.extended_palette();
    let (fill, alpha) = match status {
        button::Status::Hovered => (palette.primary.strong.color, 1.0),
        button::Status::Pressed => (palette.primary.strong.color, 0.85),
        button::Status::Disabled => (palette.primary.base.color, 0.35),
        button::Status::Active => (palette.primary.base.color, 1.0),
    };
    button::Style {
        background: Some(Background::Color(fill.scale_alpha(alpha))),
        text_color: palette.primary.base.text.scale_alpha(alpha),
        border: Border { radius: radius.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A segment of a segmented control (Tracks | Lyrics, the Settings tabs): the chosen one raised on
/// a gray track, as the Mac's segmented controls.
pub fn segment(on: bool, first: bool, last: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let palette = theme.extended_palette();
        let r = radius::CONTROL;
        let radius = iced::border::Radius {
            top_left: if first { r } else { 0.0 },
            bottom_left: if first { r } else { 0.0 },
            top_right: if last { r } else { 0.0 },
            bottom_right: if last { r } else { 0.0 },
        };
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if on {
            palette.secondary.base.color
        } else if hovered {
            palette.background.neutral.color
        } else {
            palette.background.weak.color
        };
        let text_color = palette.background.base.text;
        let text_color = if status == button::Status::Disabled { text_color.scale_alpha(0.35) } else { text_color };
        button::Style {
            background: Some(Background::Color(background)),
            text_color,
            border: Border { color: separator(theme), width: 1.0, radius },
            shadow: if on { control_shadow(theme) } else { Shadow::default() },
            ..Default::default()
        }
    }
}

/// A popover: a raised box with a shadow (the track controls, a toolbar menu).
pub fn popover(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        border: Border { color: palette.background.strong.color, width: 1.0, radius: radius::MEDIUM.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.25),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

/// The menu of a right click (`context_menu.rs`), as the menu bar's.
pub fn context_menu(theme: &Theme) -> iced::overlay::menu::Style {
    let palette = theme.extended_palette();
    let card = popover(theme);
    iced::overlay::menu::Style {
        background: Background::Color(palette.background.base.color),
        border: card.border,
        text_color: palette.background.base.text,
        selected_text_color: palette.primary.base.text,
        selected_background: Background::Color(palette.primary.base.color),
        shadow: card.shadow,
    }
}

/// The circle behind the number counted before the song: the page shows through a little.
pub fn count_number(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color.scale_alpha(0.92))),
        border: Border { color: separator(theme), width: 1.0, radius: 1000.0.into() },
        ..Default::default()
    }
}

/// A chord in the lyrics editor: on a light fill, outlined while it is open.
pub fn chip(theme: &Theme, status: button::Status, open: bool) -> button::Style {
    let palette = theme.extended_palette();
    let fill = match status {
        button::Status::Hovered | button::Status::Pressed => palette.background.neutral.color,
        _ => palette.background.weak.color,
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: palette.background.base.text,
        border: Border {
            color: if open { palette.primary.base.color } else { Color::TRANSPARENT },
            width: if open { 2.0 } else { 0.0 },
            radius: radius::SMALL.into(),
        },
        ..Default::default()
    }
}

/// The text of a chosen row, or of a plain one: the gray selection keeps the text's color.
pub fn row_text(_selected: bool) -> impl Fn(&Theme) -> text::Style {
    move |_theme| text::Style::default()
}

/// Secondary text in a row.
pub fn row_secondary(_selected: bool) -> impl Fn(&Theme) -> text::Style {
    move |theme| secondary_text(theme)
}

/// A menu in a toolbar: reads like a button, not like a field.
pub fn menu(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, pick_list::Status::Hovered | pick_list::Status::Opened { .. });
    pick_list::Style {
        text_color: palette.background.base.text,
        placeholder_color: palette.background.base.text,
        handle_color: secondary_color(theme),
        background: Background::Color(if hovered { palette.background.weak.color } else { Color::TRANSPARENT }),
        border: Border { radius: radius::MEDIUM.into(), width: 1.0, color: separator(theme) },
    }
}

/// A menu in a form (Settings, the sheets): a push button with its value, as the Mac's pop-up buttons.
pub fn popup(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    let palette = theme.extended_palette();
    let hovered = matches!(status, pick_list::Status::Hovered | pick_list::Status::Opened { .. });
    pick_list::Style {
        text_color: palette.background.base.text,
        placeholder_color: secondary_color(theme),
        handle_color: secondary_color(theme),
        background: Background::Color(if hovered {
            palette.secondary.strong.color
        } else {
            palette.secondary.base.color
        }),
        border: Border { radius: radius::CONTROL.into(), width: 1.0, color: separator(theme) },
    }
}

/// A text field: rounded, a hairline that turns to the accent while typing.
pub fn field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.extended_palette();
    let (border, width) = match status {
        text_input::Status::Focused { .. } => (palette.primary.base.color.scale_alpha(0.7), 2.0),
        text_input::Status::Hovered => (palette.background.strongest.color.scale_alpha(0.5), 1.0),
        _ => (separator(theme), 1.0),
    };
    let background = if palette.is_dark { palette.background.weak.color } else { Color::WHITE };
    text_input::Style {
        background: Background::Color(if status == text_input::Status::Disabled {
            palette.background.weak.color
        } else {
            background
        }),
        border: Border { color: border, width, radius: radius::CONTROL.into() },
        icon: secondary_color(theme),
        placeholder: palette.background.base.text.scale_alpha(0.4),
        value: palette.background.base.text,
        selection: palette.primary.base.color.scale_alpha(0.3),
    }
}

/// The search field: a field on a gray fill, as the Mac's search fields.
pub fn search_field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.extended_palette();
    let mut style = field(theme, status);
    if !matches!(status, text_input::Status::Focused { .. }) {
        style.background = Background::Color(palette.background.weak.color);
        style.border.color = Color::TRANSPARENT;
    }
    style.border.radius = radius::MEDIUM.into();
    style
}

/// A slider: the accent up to a round white knob with a hairline and a shadow, as the Mac's.
pub fn slider(theme: &Theme, status: slider_widget::Status) -> slider_widget::Style {
    let palette = theme.extended_palette();
    let knob = if palette.is_dark {
        match status {
            slider_widget::Status::Dragged => gray(190),
            _ => gray(220),
        }
    } else {
        match status {
            slider_widget::Status::Dragged => gray(236),
            _ => Color::WHITE,
        }
    };
    let rail = if palette.is_dark { Color::WHITE.scale_alpha(0.18) } else { Color::BLACK.scale_alpha(0.1) };
    slider_widget::Style {
        rail: slider_widget::Rail {
            backgrounds: (Background::Color(palette.primary.base.color), Background::Color(rail)),
            width: 4.0,
            border: Border { radius: 2.0.into(), ..Default::default() },
        },
        handle: slider_widget::Handle {
            shape: slider_widget::HandleShape::Circle { radius: 7.0 },
            background: Background::Color(knob),
            border_width: 1.0,
            border_color: if palette.is_dark { Color::TRANSPARENT } else { Color::BLACK.scale_alpha(0.16) },
        },
    }
}

/// The mark beside a slider at its usual value (the master volume's 100 %).
pub fn slider_mark(theme: &Theme) -> Color {
    theme.extended_palette().background.base.text.scale_alpha(0.45)
}

/// Buy Me a Coffee's own button: its yellow, its dark ink, in light and dark mode alike.
pub fn coffee(_theme: &Theme, status: button::Status) -> button::Style {
    let yellow = match status {
        button::Status::Hovered => Color::from_rgb8(0xFF, 0xE5, 0x33),
        button::Status::Pressed => Color::from_rgb8(0xF2, 0xD0, 0x00),
        _ => Color::from_rgb8(0xFF, 0xDD, 0x00),
    };
    button::Style {
        background: Some(yellow.into()),
        text_color: Color::from_rgb8(0x0D, 0x0C, 0x22),
        border: Border { radius: radius::MEDIUM.into(), ..Default::default() },
        ..Default::default()
    }
}

/// A switch: the accent when on, a gray track when off, and a white knob.
pub fn switch(theme: &Theme, status: toggler::Status) -> toggler::Style {
    let mut style = toggler::default(theme, status);
    let palette = theme.extended_palette();
    let on =
        matches!(status, toggler::Status::Active { is_toggled: true } | toggler::Status::Hovered { is_toggled: true });
    if !on {
        style.background = Background::Color(if palette.is_dark {
            Color::WHITE.scale_alpha(0.16)
        } else {
            Color::BLACK.scale_alpha(0.09)
        });
    }
    style.foreground = Background::Color(Color::WHITE);
    style.background_border_width = 0.0;
    style.foreground_border_width = if palette.is_dark { 0.0 } else { 0.5 };
    style.foreground_border_color = Color::BLACK.scale_alpha(0.12);
    style
}

/// A scroll bar: a thin gray thumb on no track, wider while hovered, as the Mac's overlay scrollers.
pub fn scrollbar(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let palette = theme.extended_palette();
    let thumb = if palette.is_dark { Color::WHITE.scale_alpha(0.35) } else { Color::BLACK.scale_alpha(0.3) };
    let hovered = |hovered: bool| if hovered { thumb.scale_alpha(1.5) } else { thumb };
    let (vertical_hovered, horizontal_hovered) = match status {
        scrollable::Status::Hovered { is_vertical_scrollbar_hovered, is_horizontal_scrollbar_hovered, .. } => {
            (is_vertical_scrollbar_hovered, is_horizontal_scrollbar_hovered)
        }
        scrollable::Status::Dragged { is_vertical_scrollbar_dragged, is_horizontal_scrollbar_dragged, .. } => {
            (is_vertical_scrollbar_dragged, is_horizontal_scrollbar_dragged)
        }
        scrollable::Status::Active { .. } => (false, false),
    };
    for (rail, hover) in
        [(&mut style.vertical_rail, vertical_hovered), (&mut style.horizontal_rail, horizontal_hovered)]
    {
        rail.background = None;
        rail.border = Border::default();
        rail.scroller.background = Background::Color(hovered(hover));
        rail.scroller.border = Border { radius: 4.0.into(), ..Default::default() };
    }
    style
}

/// A tooltip: a small raised box, as the Mac's help tags.
pub fn tooltip(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weakest.color)),
        text_color: Some(palette.background.base.text),
        border: Border { color: separator(theme), width: 1.0, radius: radius::SMALL.into() },
        shadow: Shadow { color: Color::BLACK.scale_alpha(0.2), offset: Vector::new(0.0, 2.0), blur_radius: 6.0 },
        ..Default::default()
    }
}
