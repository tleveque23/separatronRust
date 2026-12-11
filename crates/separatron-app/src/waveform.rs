//! The waveform lanes, the metronome's beat lane, and the time ruler above them, drawn on a canvas. Click
//! or drag a lane to move the playhead (playback pauses while dragging); drag on the ruler to choose a part
//! to loop (its edges move it), click it to move the playhead. Shift-scroll or a sideways swipe to move
//! along the song, Ctrl/⌘-scroll to zoom. The peaks of a lane are drawn once into a cache; only the playhead redraws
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
    /// A click on the ruler: move the playhead there.
    Clicked(f64),
    /// A drag on the ruler: the loop from `anchor` (an edge of the loop when `edge`) to `here`, fractions
    /// of the width. `free` (Alt held): not on the beats.
    LoopDragged {
        anchor: f64,
        edge: bool,
        here: f64,
        free: bool,
    },
    /// A drag inside the loop on the ruler: the loop moves, its start now at this fraction.
    LoopMoved {
        start: f64,
        free: bool,
    },
    LoopEnded,
}

/// The loop region in the part shown: fractions of the width (outside 0...1 when off screen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopSpan {
    pub start: f64,
    pub end: f64,
    /// Loop is on: drawn stronger.
    pub active: bool,
}

/// The part of the song shown, and where the playhead is in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub start: f64,
    pub end: f64,
    /// 0...1 when the playhead is visible.
    pub playhead: Option<f64>,
    pub loop_span: Option<LoopSpan>,
}

#[derive(Default)]
pub struct InteractionState {
    dragging: bool,
    /// The ruler: where the press was, and the loop's anchor once it is a drag.
    pressed: Option<f64>,
    loop_anchor: Option<(f64, bool)>,
    /// A drag that moves the loop: where in the loop it was grabbed, as a fraction of the width.
    loop_grab: Option<f64>,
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

/// Where a press on the ruler is, against the loop: near an edge (the other one holds still), inside, or outside.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RulerSpot {
    Edge(f64),
    Inside,
    Outside,
}

fn ruler_spot(view: &View, fraction: f64, width: f32) -> RulerSpot {
    /// This close to an edge of the loop, a drag moves that edge.
    const EDGE: f32 = 6.0;
    let Some(span) = view.loop_span else { return RulerSpot::Outside };
    let near = |edge: f64| ((edge - fraction) as f32 * width).abs() <= EDGE;
    if near(span.end) {
        RulerSpot::Edge(span.start)
    } else if near(span.start) {
        RulerSpot::Edge(span.end)
    } else if fraction > span.start && fraction < span.end {
        RulerSpot::Inside
    } else {
        RulerSpot::Outside
    }
}

/// The ruler: a click moves the playhead; a drag chooses the part to loop, moves an edge of the loop, or,
/// grabbed inside it, moves the whole loop.
fn interact_ruler<M>(
    state: &mut InteractionState,
    event: &Event,
    bounds: Rectangle,
    cursor: mouse::Cursor,
    view: &View,
    on_event: fn(LaneEvent) -> M,
) -> Option<Action<M>> {
    /// A drag shorter than this is a click.
    const CLICK: f32 = 3.0;
    let width = bounds.width.max(1.0);
    let fraction = |point: Point| f64::from(((point.x - bounds.x) / width).clamp(0.0, 1.0));
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
            let position = cursor.position_over(bounds)?;
            state.pressed = Some(fraction(position));
            state.loop_anchor = None;
            state.loop_grab = None;
            Some(Action::capture())
        }
        Event::Mouse(mouse::Event::CursorMoved { position }) if state.pressed.is_some() => {
            let pressed = state.pressed?;
            let here = f64::from((position.x - bounds.x) / width);
            let free = state.modifiers.alt();
            if state.loop_anchor.is_none() && state.loop_grab.is_none() {
                if ((here - pressed) as f32 * width).abs() < CLICK {
                    return Some(Action::capture());
                }
                match ruler_spot(view, pressed, width) {
                    RulerSpot::Edge(other) => state.loop_anchor = Some((other, true)),
                    RulerSpot::Inside => {
                        state.loop_grab = Some(pressed - view.loop_span.map_or(pressed, |span| span.start));
                    }
                    RulerSpot::Outside => state.loop_anchor = Some((pressed, false)),
                }
            }
            if let Some(grab) = state.loop_grab {
                return Some(
                    Action::publish(on_event(LaneEvent::LoopMoved { start: here - grab, free })).and_capture(),
                );
            }
            let (anchor, edge) = state.loop_anchor?;
            let here = here.clamp(0.0, 1.0);
            Some(Action::publish(on_event(LaneEvent::LoopDragged { anchor, edge, here, free })).and_capture())
        }
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.pressed.is_some() => {
            let pressed = state.pressed.take()?;
            let dragged = state.loop_anchor.take().is_some() | state.loop_grab.take().is_some();
            let event = if dragged { LaneEvent::LoopEnded } else { LaneEvent::Clicked(pressed) };
            Some(Action::publish(on_event(event)).and_capture())
        }
        _ => interact(state, event, bounds, cursor, on_event),
    }
}

/// The loop region, tinted with the accent, its edges marked.
fn draw_loop(frame: &mut Frame, view: &View, theme: &Theme) {
    let Some(span) = view.loop_span else { return };
    if span.end <= 0.0 || span.start >= 1.0 {
        return;
    }
    let width = frame.width();
    let left = span.start.max(0.0) as f32 * width;
    let right = span.end.min(1.0) as f32 * width;
    let accent = theme.palette().primary;
    frame.fill_rectangle(
        Point::new(left, 0.0),
        Size::new(right - left, frame.height()),
        accent.scale_alpha(if span.active { 0.16 } else { 0.07 }),
    );
    let edge = accent.scale_alpha(if span.active { 0.8 } else { 0.35 });
    if span.start >= 0.0 {
        frame.fill_rectangle(Point::new(left, 0.0), Size::new(1.0, frame.height()), edge);
    }
    if span.end <= 1.0 {
        frame.fill_rectangle(Point::new(right - 1.0, 0.0), Size::new(1.0, frame.height()), edge);
    }
}

/// The loop on the ruler: a band in the accent color, stronger while it loops, that is grabbed to move it.
fn draw_loop_band(frame: &mut Frame, view: &View, theme: &Theme) {
    let Some(span) = view.loop_span else { return };
    if span.end <= 0.0 || span.start >= 1.0 {
        return;
    }
    let width = frame.width();
    let left = span.start.max(0.0) as f32 * width;
    let right = span.end.min(1.0) as f32 * width;
    let accent = theme.palette().primary;
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(left, 0.0),
            Size::new((right - left).max(1.0), frame.height()),
            radius::SMALL.into(),
        ),
        accent.scale_alpha(if span.active { 0.45 } else { 0.2 }),
    );
}

/// Where the song plays, on the ruler: a triangle pointing down, on top of the line drawn over the lanes.
fn draw_playhead_handle(frame: &mut Frame, view: &View, theme: &Theme) {
    if let Some(fraction) = view.playhead {
        const HALF: f32 = 6.0;
        let x = fraction as f32 * frame.width();
        let bottom = frame.height();
        let path = Path::new(|path| {
            path.move_to(Point::new(x - HALF, bottom - 2.0 * HALF));
            path.line_to(Point::new(x + HALF, bottom - 2.0 * HALF));
            path.line_to(Point::new(x, bottom));
            path.close();
        });
        frame.fill(&path, theme.palette().text);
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
        vec![waveform]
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
        interact_ruler(state, event, bounds, cursor, &self.view, self.on_event)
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
        draw_loop_band(&mut frame, &self.view, theme);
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
        draw_playhead_handle(&mut frame, &self.view, theme);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.loop_grab.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if state.loop_anchor.is_some() {
            return mouse::Interaction::ResizingHorizontally;
        }
        let Some(position) = cursor.position_in(bounds) else {
            return if state.pressed.is_some() { mouse::Interaction::Pointer } else { mouse::Interaction::default() };
        };
        let width = bounds.width.max(1.0);
        match ruler_spot(&self.view, f64::from(position.x / width), width) {
            RulerSpot::Edge(_) => mouse::Interaction::ResizingHorizontally,
            RulerSpot::Inside => mouse::Interaction::Grab,
            RulerSpot::Outside => mouse::Interaction::Pointer,
        }
    }
}

/// The metronome's lane: a tick on each beat shown, longer on the first beat of a bar.
pub struct Beats<M> {
    /// Fractions of the width, and whether the beat starts a bar.
    pub beats: Vec<(f32, bool)>,
    pub dimmed: bool,
    pub on_event: fn(LaneEvent) -> M,
}

impl<M> Program<M> for Beats<M> {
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
        let background = theme.extended_palette().background.strong.color.scale_alpha(0.35);
        frame.fill(&Path::rounded_rectangle(Point::ORIGIN, frame.size(), radius::SMALL.into()), background);
        let alpha = if self.dimmed { 0.45 } else { 1.0 };
        let (height, width) = (frame.height(), frame.width());
        let secondary = crate::style::secondary_color(theme).scale_alpha(alpha);
        let accent = theme.palette().primary.scale_alpha(alpha);
        // Too close together to read: the first beats of the bars only.
        let crowded = width / self.beats.len().max(1) as f32 > 0.0 && width / (self.beats.len().max(1) as f32) < 4.0;
        for &(fraction, bar) in &self.beats {
            if crowded && !bar {
                continue;
            }
            let x = fraction * width;
            if bar {
                frame.fill_rectangle(Point::new(x - 1.0, space::XS), Size::new(2.0, height - space::SM), accent);
            } else {
                frame.fill_rectangle(Point::new(x - 0.5, height / 3.0), Size::new(1.0, height / 3.0), secondary);
            }
        }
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

/// Over the ruler and every lane, from top to bottom: the loop region, tinted, and the line where the song
/// plays. Draws only: the pointer goes through to the lanes and the ruler under it.
pub struct Overlay {
    pub view: View,
}

impl<M> Program<M> for Overlay {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        draw_loop(&mut frame, &self.view, theme);
        draw_playhead(&mut frame, &self.view, theme);
        vec![frame.into_geometry()]
    }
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
