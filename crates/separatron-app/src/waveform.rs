//! The waveform lanes and the time ruler above them, drawn on a canvas. Click or drag to move the
//! playhead (playback pauses while dragging), Shift-scroll or a sideways swipe to move along the song,
//! Ctrl/⌘-scroll to zoom. The peaks of a lane are drawn once into a cache; only the playhead redraws
//! while the song plays.

use crate::style::{radius, size, space};
use iced::keyboard::Modifiers;
use iced::mouse::{self, ScrollDelta};
use iced::widget::canvas::{self, Action, Cache, Event, Frame, Geometry, Path, Program};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};
use separatron_core::{MixRules, Peaks};
use std::cell::Cell;
use std::sync::Arc;

/// What a lane or the ruler asks of the mixer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LaneEvent {
    /// A press: pause, and move the playhead to this fraction of the visible part.
    ScrubStarted(f64),
    Scrubbed(f64),
    ScrubEnded,
    /// Move the view by this fraction of its width (positive: later in the song).
    Pan(f64),
    /// Zoom by this factor around this fraction of the width.
    Zoom(f64, f64),
}

/// The part of the song shown, and where the playhead is in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub start: f64,
    pub end: f64,
    /// 0...1 when the playhead is visible.
    pub playhead: Option<f64>,
}

#[derive(Default)]
pub struct InteractionState {
    dragging: bool,
    modifiers: Modifiers,
    cache: Cache,
    /// What the cache was drawn for.
    key: Cell<Option<CacheKey>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CacheKey {
    start: f64,
    end: f64,
    peaks: usize,
    dimmed: bool,
    width: f32,
    dark: bool,
}

/// Handles the pointer for a lane or the ruler.
fn interact<M>(
    state: &mut InteractionState,
    event: &Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
    on_event: fn(LaneEvent) -> M,
) -> Option<Action<M>> {
    let fraction = |point: Point| f64::from(((point.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0));
    match event {
        Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
            state.modifiers = *modifiers;
            None
        }
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let position = cursor.position_in(bounds)?;
            state.dragging = true;
            let point = Point::new(position.x + bounds.x, position.y + bounds.y);
            Some(Action::publish(on_event(LaneEvent::ScrubStarted(fraction(point)))).and_capture())
        }
        Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
            Some(Action::publish(on_event(LaneEvent::Scrubbed(fraction(*position)))).and_capture())
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
            state.dragging = false;
            Some(Action::publish(on_event(LaneEvent::ScrubEnded)).and_capture())
        }
        Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
            let position = cursor.position_over(bounds)?;
            let (x, y) = match *delta {
                ScrollDelta::Lines { x, y } => (x * 40.0, y * 40.0),
                ScrollDelta::Pixels { x, y } => (x, y),
            };
            if state.modifiers.command() || state.modifiers.control() {
                let factor = (1.0 + f64::from(y) / 200.0).clamp(0.5, 2.0);
                Some(Action::publish(on_event(LaneEvent::Zoom(factor, fraction(position)))).and_capture())
            } else if state.modifiers.shift() && y != 0.0 {
                Some(Action::publish(on_event(LaneEvent::Pan(-f64::from(y / bounds.width.max(1.0))))).and_capture())
            } else if x.abs() > y.abs() {
                Some(Action::publish(on_event(LaneEvent::Pan(-f64::from(x / bounds.width.max(1.0))))).and_capture())
            } else {
                // Up and down scroll the track list.
                None
            }
        }
        _ => None,
    }
}

fn draw_playhead(frame: &mut Frame, view: &View, theme: &Theme) {
    if let Some(fraction) = view.playhead {
        const LINE: f32 = 1.5;
        let x = fraction as f32 * frame.width();
        frame.fill_rectangle(Point::new(x - LINE / 2.0, 0.0), Size::new(LINE, frame.height()), theme.palette().text);
    }
}

/// One track's lane, or several drawn over each other (the folded Drums group).
pub struct Lane<M> {
    pub layers: Vec<(Arc<Peaks>, Color)>,
    pub view: View,
    /// A track that is off.
    pub dimmed: bool,
    /// Peaks still being read: a lighter background.
    pub loading: bool,
    pub on_event: fn(LaneEvent) -> M,
}

impl<M> Program<M> for Lane<M> {
    type State = InteractionState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        interact(state, event, bounds, cursor, self.on_event)
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let key = CacheKey {
            start: self.view.start,
            end: self.view.end,
            peaks: self
                .layers
                .iter()
                .map(|(peaks, _)| Arc::as_ptr(peaks) as usize)
                .fold(0, |a, b| a ^ b.rotate_left(7)),
            dimmed: self.dimmed,
            width: bounds.width,
            dark: theme.extended_palette().is_dark,
        };
        if state.key.get() != Some(key) {
            state.cache.clear();
            state.key.set(Some(key));
        }
        let waveform = state.cache.draw(renderer, bounds.size(), |frame| {
            let background =
                theme.extended_palette().background.strong.color.scale_alpha(if self.loading { 0.2 } else { 0.35 });
            frame.fill(&Path::rounded_rectangle(Point::ORIGIN, frame.size(), radius::SMALL.into()), background);
            let columns = frame.width().floor().max(0.0) as usize;
            let middle = frame.height() / 2.0;
            let reach = middle - space::XS;
            for (peaks, color) in &self.layers {
                let path = Path::new(|builder| {
                    for (index, (low, high)) in
                        peaks.columns(self.view.start, self.view.end, columns).into_iter().enumerate()
                    {
                        let top = middle - high.min(1.0) * reach;
                        let bottom = middle - low.max(-1.0) * reach;
                        builder.rectangle(Point::new(index as f32, top), Size::new(1.0, (bottom - top).max(0.5)));
                    }
                });
                frame.fill(&path, color.scale_alpha(if self.dimmed { 0.35 } else { 1.0 }));
            }
        });
        let mut playhead = Frame::new(renderer, bounds.size());
        draw_playhead(&mut playhead, &self.view, theme);
        vec![waveform, playhead.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.dragging || cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Time marks above the lanes. The step grows with the visible length.
pub struct Ruler<M> {
    pub view: View,
    pub on_event: fn(LaneEvent) -> M,
}

impl<M> Program<M> for Ruler<M> {
    type State = InteractionState;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        interact(state, event, bounds, cursor, self.on_event)
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let visible = self.view.end - self.view.start;
        if visible > 0.0 && bounds.width > 0.0 {
            let color = crate::style::secondary_color(theme);
            let step = ruler_step(visible, f64::from(bounds.width));
            let mut time = (self.view.start / step).ceil() * step;
            while time <= self.view.end {
                let x = ((time - self.view.start) / visible) as f32 * bounds.width;
                frame.fill_rectangle(Point::new(x, bounds.height - space::SM), Size::new(1.0, space::SM), color);
                // A label that would run past the right edge is left out.
                if x + 40.0 > bounds.width {
                    time += step;
                    continue;
                }
                let label = if step < 1.0 { format!("{time:.1}") } else { MixRules::timecode(time) };
                frame.fill_text(canvas::Text {
                    content: label,
                    position: Point::new(x + space::XS, 0.0),
                    color,
                    size: size::CAPTION.into(),
                    ..canvas::Text::default()
                });
                time += step;
            }
        }
        draw_playhead(&mut frame, &self.view, theme);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.dragging || cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Seconds between two marks: about one mark per 80 points.
pub fn ruler_step(visible: f64, width: f64) -> f64 {
    const STEPS: [f64; 11] = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0];
    let wanted = visible / (width / 80.0).max(1.0);
    STEPS.into_iter().find(|step| *step >= wanted).unwrap_or(600.0)
}

#[cfg(test)]
mod tests {
    use super::ruler_step;

    #[test]
    fn the_ruler_marks_about_every_80_points() {
        assert_eq!(ruler_step(240.0, 800.0), 30.0);
        assert_eq!(ruler_step(10.0, 800.0), 1.0);
        assert_eq!(ruler_step(4.0, 800.0), 0.5);
        assert_eq!(ruler_step(100_000.0, 800.0), 600.0);
    }
}
