//! Icons: Lucide (ISC, `fonts/LUCIDE-LICENSE.txt`), a few of its glyphs kept in `fonts/lucide.ttf`, all drawn
//! with the same line so they read as one set, like the SF Symbols of the Mac app. To add one: find its code
//! in lucide-static's `font/info.json`, subset the font again with it (`pyftsubset`), and name it here.

use iced::widget::{Text, text};
use iced::{Font, alignment};

pub const FONT_BYTES: &[u8] = include_bytes!("../fonts/lucide.ttf");
pub const FONT: Font = Font::with_name("lucide");

pub const SKIP_BACK: char = '\u{e15f}';
pub const REPEAT: char = '\u{e146}';
pub const TURTLE: char = '\u{e4f9}';
pub const RABBIT: char = '\u{e4f6}';
pub const RESET: char = '\u{e148}';
pub const ZOOM_IN: char = '\u{e1b6}';
pub const ZOOM_OUT: char = '\u{e1b7}';
pub const SLIDERS: char = '\u{e29a}';
pub const QUOTE: char = '\u{e49e}';
pub const MUSIC: char = '\u{e122}';
pub const CHORDS: char = '\u{e34a}';
pub const LAYERS: char = '\u{e529}';
pub const SHARE: char = '\u{e155}';
pub const PENCIL: char = '\u{e1f9}';
pub const FILE_TEXT: char = '\u{e0cc}';
pub const PANEL_LEFT: char = '\u{e12a}';
pub const PANEL_RIGHT: char = '\u{e431}';
pub const VOLUME: char = '\u{e1ab}';
pub const VOLUME_OFF: char = '\u{e1ac}';
pub const CHEVRON_RIGHT: char = '\u{e06f}';
pub const CHEVRON_DOWN: char = '\u{e06d}';
pub const PLUS: char = '\u{e13d}';
pub const ARROW_UP_DOWN: char = '\u{e37d}';
pub const LIST_MUSIC: char = '\u{e2e0}';
pub const CLOCK: char = '\u{e087}';
pub const STOP: char = '\u{e083}';
pub const CHECK: char = '\u{e06c}';
pub const METRONOME: char = '\u{e6bc}';
pub const SPLIT: char = '\u{e440}';
pub const MERGE: char = '\u{e43f}';
pub const GRID: char = '\u{e0e9}';

/// An icon at this size, centered in a square of the same size.
pub fn icon<'a>(glyph: char, size: f32) -> Text<'a> {
    text(glyph.to_string())
        .font(FONT)
        .size(size)
        .line_height(1.0)
        .width(size)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
}

/// Where a tip shows: under the button, or above it in a bar at the bottom of the window.
pub use iced::widget::tooltip::Position as TipPosition;

/// A borderless icon button with its tip under it, like a toolbar button of the Mac app.
pub fn button<'a, M: Clone + 'a>(glyph: char, tip: &'a str, message: Option<M>) -> iced::Element<'a, M> {
    button_at(glyph, tip, TipPosition::Bottom, message)
}

/// An icon button with its tip where it is asked.
pub fn button_at<'a, M: Clone + 'a>(
    glyph: char,
    tip: &'a str,
    position: TipPosition,
    message: Option<M>,
) -> iced::Element<'a, M> {
    tip_over(
        iced::widget::button(icon(glyph, SIZE)).style(crate::style::toolbar).padding(PADDING).on_press_maybe(message),
        tip,
        position,
    )
}

/// An icon button that stays lit while it is on (Loop, Chords, the inspector).
pub fn toggle<'a, M: Clone + 'a>(glyph: char, tip: &'a str, on: bool, message: Option<M>) -> iced::Element<'a, M> {
    toggle_at(glyph, tip, TipPosition::Bottom, on, message)
}

/// An icon toggle with its tip where it is asked.
pub fn toggle_at<'a, M: Clone + 'a>(
    glyph: char,
    tip: &'a str,
    position: TipPosition,
    on: bool,
    message: Option<M>,
) -> iced::Element<'a, M> {
    tip_over(
        iced::widget::button(icon(glyph, SIZE))
            .style(crate::style::icon_toggle(on))
            .padding(PADDING)
            .on_press_maybe(message),
        tip,
        position,
    )
}

/// Play or pause: the accent-filled circle of the Mac app.
pub fn play<'a, M: Clone + 'a>(
    playing: bool,
    diameter: f32,
    tip: &'a str,
    position: TipPosition,
    message: Option<M>,
) -> iced::Element<'a, M> {
    let inner = iced::widget::canvas(PlayGlyph { playing }).width(diameter).height(diameter);
    tip_over(
        iced::widget::button(inner)
            .style(move |theme, status| crate::style::play_button(theme, status, diameter / 2.0))
            .padding(0)
            .on_press_maybe(message),
        tip,
        position,
    )
}

/// The tuner's button: a tuning fork, as in the Mac app (Lucide has none), in Lucide's line.
pub fn tuning_fork<'a, M: Clone + 'a>(tip: &'a str, message: Option<M>) -> iced::Element<'a, M> {
    tip_over(
        iced::widget::button(iced::widget::canvas(TuningFork).width(SIZE).height(SIZE))
            .style(crate::style::toolbar)
            .padding(PADDING)
            .on_press_maybe(message),
        tip,
        TipPosition::Bottom,
    )
}

struct TuningFork;

impl<M> iced::widget::canvas::Program<M> for TuningFork {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::Point;
        use iced::widget::canvas::{Frame, LineCap, Path, Stroke};
        let mut frame = Frame::new(renderer, bounds.size());
        // Lucide's square of 24, its lines 2 wide.
        let unit = bounds.width / 24.0;
        let at = |x: f32, y: f32| Point::new(x * unit, y * unit);
        let fork = Path::new(|path| {
            path.move_to(at(8.0, 2.5));
            path.line_to(at(8.0, 10.0));
            path.bezier_curve_to(at(8.0, 15.0), at(16.0, 15.0), at(16.0, 10.0));
            path.line_to(at(16.0, 2.5));
            path.move_to(at(12.0, 13.75));
            path.line_to(at(12.0, 21.5));
        });
        frame.stroke(
            &fork,
            Stroke { line_cap: LineCap::Round, ..Stroke::default() }
                .with_width(2.0 * unit)
                .with_color(theme.palette().text),
        );
        vec![frame.into_geometry()]
    }
}

/// The size of an icon in a button.
pub const SIZE: f32 = 18.0;
const PADDING: [f32; 2] = [5.0, 7.0];

pub(crate) fn tip_over<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
    tip: &'a str,
    position: TipPosition,
) -> iced::Element<'a, M> {
    use iced::widget::{container, tooltip};
    if tip.is_empty() {
        return content.into();
    }
    tooltip(
        content,
        container(text(tip).size(crate::style::size::CALLOUT))
            .padding(crate::style::space::SM)
            .style(crate::style::tooltip),
        position,
    )
    .gap(crate::style::space::XS)
    .into()
}

/// The filled triangle or bars of the play button, in the text color on the accent.
struct PlayGlyph {
    playing: bool,
}

impl<M> iced::widget::canvas::Program<M> for PlayGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::{Frame, Path};
        use iced::{Point, Size};
        let mut frame = Frame::new(renderer, bounds.size());
        let color = theme.extended_palette().primary.base.text;
        let d = bounds.width.min(bounds.height);
        let (cx, cy) = (bounds.width / 2.0, bounds.height / 2.0);
        if self.playing {
            let (w, h, gap) = (d * 0.11, d * 0.38, d * 0.09);
            for x in [cx - gap / 2.0 - w, cx + gap / 2.0] {
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x, cy - h / 2.0), Size::new(w, h), (w * 0.3).into()),
                    color,
                );
            }
        } else {
            // A little right of the middle, so it looks centered.
            let h = d * 0.40;
            let w = h * 0.9;
            let left = cx - w * 0.4;
            let path = Path::new(|path| {
                path.move_to(Point::new(left, cy - h / 2.0));
                path.line_to(Point::new(left + w, cy));
                path.line_to(Point::new(left, cy + h / 2.0));
                path.close();
            });
            frame.fill(&path, color);
        }
        vec![frame.into_geometry()]
    }
}
