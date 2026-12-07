//! The chords under the tracks (Show Chords), or beside the player under the lyrics: one box per chord,
//! the one playing filled with the accent. Lined up with the waveforms when the view is zoomed in enough to
//! read every chord (`ChordScale`); else on its own scale, scrolling past its own playhead. A click on a box
//! moves the playhead to that chord. Port of the Mac app's `ChordLane`.

use crate::style::{radius, size, space};
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program};
use iced::{Color, Font, Point, Rectangle, Renderer, Size, Theme, font};
use separatron_core::chords::ChordScaleInput;
use separatron_core::{ChordRules, ChordScale, ChordSpan, TimelineWindow, text};
use std::sync::Arc;

pub const HEIGHT: f32 = 44.0;
const PLAYHEAD: f32 = 1.5;

/// The points a chord's box needs to show its whole name (semibold, callout size).
pub fn label_width(name: &str) -> f64 {
    text::char_count(name) as f64 * 8.5 + f64::from(space::SM + space::XS) + 4.0
}

/// What the lane draws.
pub struct ChordLane<M> {
    pub spans: Arc<Vec<ChordSpan>>,
    pub label_widths: Arc<Vec<f64>>,
    pub window: TimelineWindow,
    pub duration: f64,
    pub position: f64,
    pub has_tracks: bool,
    /// Where the waveforms start and how wide they are, from the lane's left edge; `None` under the lyrics,
    /// where the chords keep their own scale.
    pub aligned: Option<(f32, f32)>,
    pub on_seek: fn(f64) -> M,
}

impl<M> ChordLane<M> {
    /// The scale, and where it starts from the lane's left edge.
    fn scale(&self, width: f32) -> (ChordScale, f32) {
        let input = |width: f32, allows_timeline: bool| ChordScaleInput {
            label_widths: &self.label_widths,
            allows_timeline,
            ..ChordScaleInput::new(&self.spans, self.window, self.duration, self.position, f64::from(width))
        };
        if let Some((left, aligned_width)) = self.aligned {
            let scale = ChordScale::new(input(aligned_width, true));
            if scale.follows_timeline {
                return (scale, left);
            }
        }
        (ChordScale::new(input(width, false)), 0.0)
    }
}

impl<M> Program<M> for ChordLane<M> {
    type State = ();

    fn update(&self, _state: &mut (), event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Action<M>> {
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else { return None };
        let position = cursor.position_in(bounds)?;
        let (scale, left) = self.scale(bounds.width);
        let time = scale.time_at_x(f64::from(position.x - left));
        let index = ChordRules::index_at(time, &self.spans)?;
        Some(Action::publish((self.on_seek)(self.spans[index].start)).and_capture())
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
        let (scale, left) = self.scale(bounds.width);
        let palette = theme.extended_palette();
        let playing = ChordRules::index_at(self.position, &self.spans);
        let box_color = palette.background.strong.color.scale_alpha(0.45);
        for (index, span) in self.spans.iter().enumerate() {
            let Some(name) = span.name() else { continue };
            let x0 = left + scale.x(span.start) as f32;
            let x1 = left + scale.x(span.end) as f32;
            if x1 <= left || x0 >= bounds.width {
                continue;
            }
            let x0 = x0.max(left - 2.0);
            let rect = Rectangle::new(Point::new(x0 + 1.0, 0.0), Size::new((x1 - x0 - 2.0).max(1.0), bounds.height));
            let is_playing = playing == Some(index);
            let fill = if is_playing { palette.primary.base.color } else { box_color };
            frame.fill(&Path::rounded_rectangle(rect.position(), rect.size(), radius::SMALL.into()), fill);
            let needed = label_width(&name) as f32 - space::XS;
            if needed > rect.width {
                continue;
            }
            // The name stays in view while the start of a long chord scrolls away.
            let text_width = needed - space::SM;
            let x = (rect.x.max(left) + space::XS).min(rect.x + rect.width - text_width - space::XS);
            frame.fill_text(canvas::Text {
                content: name,
                position: Point::new(x, bounds.height / 2.0),
                color: if is_playing { palette.primary.base.text } else { palette.background.base.text },
                size: size::CALLOUT.into(),
                font: Font { weight: font::Weight::Semibold, ..Font::DEFAULT },
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        }
        if self.has_tracks {
            let x = if scale.follows_timeline {
                let fraction = self.window.fraction_of(self.position, self.duration);
                (0.0..=1.0).contains(&fraction).then(|| left + fraction as f32 * self.aligned.map_or(0.0, |(_, w)| w))
            } else {
                Some(scale.x(self.position) as f32)
            };
            if let Some(x) = x {
                frame.fill_rectangle(
                    Point::new(x - PLAYHEAD / 2.0, 0.0),
                    Size::new(PLAYHEAD, bounds.height),
                    theme.palette().text,
                );
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &(), bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// The color of chord names in the lyrics: the accent, readable on the background.
pub fn chord_color(theme: &Theme) -> Color {
    theme.palette().primary
}
