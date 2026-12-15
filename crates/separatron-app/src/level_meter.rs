//! The level meter in its column at the right of the tracks: one bar per channel that follows what is heard,
//! green, then yellow near full scale, red above it (`core::LevelMeterRules`), with a mark that holds the
//! highest level a moment and a red light on top that stays on two seconds after the sound went over (a
//! click turns it off). The red zone is tinted even in silence, so people see where not to go. Drawn on
//! a canvas from the levels the player measured; nothing is kept between frames.

use crate::i18n::t;
use crate::style::{size, space};
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};
use separatron_core::{LevelMeterRules, LevelZone, MeterChannel};

/// The column's width.
pub const WIDTH: f32 = 48.0;
const BAR: f32 = 8.0;
const BAR_GAP: f32 = 2.0;
const LIGHT: f32 = 8.0;
const LABEL_GAP: f32 = 4.0;
/// Room under the bars for the channels' letters.
const FOOT: f32 = 16.0;

/// The meter as drawn now.
pub struct LevelMeter<M> {
    pub channels: [MeterChannel; 2],
    /// Seconds on the clock the channels were updated with.
    pub now: f64,
    /// A click on the red light.
    pub on_clear: M,
}

/// The color of a zone: macOS's system green, yellow and red.
pub fn zone_color(zone: LevelZone, dark: bool) -> Color {
    match (zone, dark) {
        (LevelZone::Normal, false) => Color::from_rgb8(52, 199, 89),
        (LevelZone::Normal, true) => Color::from_rgb8(48, 209, 88),
        (LevelZone::High, false) => Color::from_rgb8(255, 204, 0),
        (LevelZone::High, true) => Color::from_rgb8(255, 214, 10),
        (LevelZone::Over, false) => Color::from_rgb8(255, 59, 48),
        (LevelZone::Over, true) => Color::from_rgb8(255, 69, 58),
    }
}

/// The parts of the meter in a column of this size.
struct Layout {
    light: Rectangle,
    /// The bars' area: the scale runs from its bottom (floor) to its top.
    top: f32,
    bottom: f32,
    left: f32,
}

impl Layout {
    fn new(bounds: Size) -> Self {
        let left = space::XS;
        let light = Rectangle::new(Point::new(left, 0.0), Size::new(2.0 * BAR + BAR_GAP, LIGHT));
        let top = LIGHT + space::SM;
        let bottom = (bounds.height - FOOT).max(top + 1.0);
        Self { light, top, bottom, left }
    }

    /// The y of a level in dB.
    fn y(&self, decibels: f64) -> f32 {
        self.bottom - (self.bottom - self.top) * LevelMeterRules::fraction(decibels) as f32
    }
}

impl<M: Clone> Program<M> for LevelMeter<M> {
    type State = ();

    fn update(&self, _state: &mut (), event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else { return None };
        let position = cursor.position_in(bounds)?;
        let layout = Layout::new(bounds.size());
        let over = self.channels.iter().any(|channel| channel.is_over(self.now));
        (over && position.y <= layout.top).then(|| Action::publish(self.on_clear.clone()).and_capture())
    }

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let layout = Layout::new(bounds.size());
        let dark = theme.extended_palette().is_dark;
        let text = theme.palette().text;
        let ground = text.scale_alpha(if dark { 0.12 } else { 0.08 });
        let over_y = layout.y(LevelMeterRules::OVER_DB);
        let high_y = layout.y(LevelMeterRules::HIGH_DB);
        let red = zone_color(LevelZone::Over, dark);

        // The red light.
        let lit = self.channels.iter().any(|channel| channel.is_over(self.now));
        frame.fill(
            &Path::rounded_rectangle(layout.light.position(), layout.light.size(), 2.0.into()),
            if lit { red } else { ground },
        );

        for (index, channel) in self.channels.iter().enumerate() {
            let x = layout.left + index as f32 * (BAR + BAR_GAP);
            let height = layout.bottom - layout.top;
            // The empty bar, its red zone tinted.
            frame.fill_rectangle(Point::new(x, layout.top), Size::new(BAR, height), ground);
            frame.fill_rectangle(Point::new(x, layout.top), Size::new(BAR, over_y - layout.top), red.scale_alpha(0.22));
            // The level, in the colors of the zones it reaches.
            let level_y = layout.y(channel.level);
            for (from, to, zone) in [
                (layout.bottom, high_y, LevelZone::Normal),
                (high_y, over_y, LevelZone::High),
                (over_y, layout.top, LevelZone::Over),
            ] {
                let top = to.max(level_y);
                if top < from {
                    frame.fill_rectangle(Point::new(x, top), Size::new(BAR, from - top), zone_color(zone, dark));
                }
            }
            // The mark at the highest recent level.
            if channel.hold > LevelMeterRules::FLOOR_DB {
                let y = layout.y(channel.hold);
                let color = zone_color(LevelMeterRules::zone(channel.hold), dark);
                frame.fill_rectangle(Point::new(x, (y - 1.0).max(layout.top)), Size::new(BAR, 2.0), color);
            }
            let letter = if index == 0 { t("L") } else { t("R") };
            frame.fill_text(canvas::Text {
                content: letter.to_owned(),
                position: Point::new(x + BAR / 2.0, layout.bottom + space::XS),
                color: text.scale_alpha(0.6),
                size: size::CAPTION.into(),
                align_x: iced::alignment::Horizontal::Center.into(),
                ..canvas::Text::default()
            });
        }

        // The scale.
        let labels_x = layout.left + 2.0 * BAR + BAR_GAP + LABEL_GAP;
        for tick in LevelMeterRules::TICKS {
            let y = layout.y(tick);
            frame.fill_text(canvas::Text {
                content: LevelMeterRules::tick_label(tick),
                position: Point::new(labels_x, y),
                color: if tick == LevelMeterRules::OVER_DB { text.scale_alpha(0.85) } else { text.scale_alpha(0.6) },
                size: (size::CAPTION - 1.0).into(),
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let over = self.channels.iter().any(|channel| channel.is_over(self.now));
        match cursor.position_in(bounds) {
            Some(position) if over && position.y <= Layout::new(bounds.size()).top => mouse::Interaction::Pointer,
            _ => mouse::Interaction::default(),
        }
    }
}
