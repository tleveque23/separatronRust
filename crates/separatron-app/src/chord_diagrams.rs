//! The guitar chord diagrams under the tracks, with the chords shown (View > Show Chord Diagrams, Ctrl+Shift+G): the chord playing
//! in the middle, the ones before and after fading away on each side, sliding along as the song plays
//! (`core::ChordDiagramStrip`). Its own checkbox turns it on and off; its top edge, dragged, sets its height.
//! With a capo, the shapes played, as in the chord lane. Port of the Mac app's `ChordDiagrams.swift`.

use crate::App;
use crate::Message;
use crate::chord_picker::PickerMessage;
use crate::i18n::t;
use crate::mixer::MixerMessage;
use crate::style::{self, size, space};
use iced::mouse;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program, Stroke};
use iced::widget::{canvas as canvas_widget, checkbox, column, container, row, rule, text};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use separatron_core::{ChordDiagramStrip, ChordSpan, GuitarChord};
use separatron_library::Song;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const DEFAULT_HEIGHT: f32 = 168.0;
pub const MIN_HEIGHT: f32 = 96.0;
pub const MAX_HEIGHT: f32 = 420.0;
/// The strip at the top edge that the mouse drags.
const HANDLE: f32 = space::SM;

impl App {
    /// The section under the tracks: its checkbox, then the diagrams when it is on.
    pub(crate) fn chord_diagrams(&self, song: &Song) -> Element<'_, Message> {
        let header = row![
            checkbox(self.show_chord_diagrams)
                .label(t("Chord Diagrams"))
                .size(14)
                .text_size(size::CALLOUT)
                .on_toggle(|_| Message::ToggleChordDiagrams),
        ]
        .align_y(Alignment::Center)
        .padding([space::XS, space::LG]);
        let top: Element<'_, Message> = if self.show_chord_diagrams {
            // The line over the section, with the strip the mouse drags around it.
            iced::widget::stack![
                container(rule::horizontal(1)).height(HANDLE).align_y(Alignment::Center),
                canvas_widget(ResizeHandle { height: self.chord_diagrams_height }).width(Length::Fill).height(HANDLE),
            ]
            .into()
        } else {
            rule::horizontal(1).into()
        };
        let mut section = column![top, header];
        if self.show_chord_diagrams {
            section = section.push(
                container(self.diagrams_or_status(song))
                    .height(self.chord_diagrams_height)
                    .width(Length::Fill)
                    .padding(iced::Padding::default().bottom(space::SM)),
            );
        }
        section.into()
    }

    fn diagrams_or_status(&self, song: &Song) -> Element<'_, Message> {
        let finding = self.snapshot.is_finding_chords(song.id);
        if !finding && !self.texts.diagram_chords.is_empty() {
            return canvas_widget(ChordDiagrams {
                chords: Arc::clone(&self.texts.diagram_chords),
                shapes: Arc::clone(&self.texts.diagram_shapes),
                position: self.mixer.position(),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        }
        let status: Element<'_, Message> = if finding {
            let running = self.snapshot.is_running(separatron_engine::queue::Analysis::Chords, song.id);
            let label = if running { t("Finding the chords…") } else { t("Waiting to find the chords…") };
            let fraction = self.snapshot.analysis_progress.filter(|_| running);
            crate::lyrics_view::analysis_progress(label.to_owned(), fraction, Length::Fixed(240.0))
        } else if let Some(error) = self.snapshot.chord_errors.get(&song.id) {
            text(format!("⚠ {}", crate::i18n::t_str(error))).style(style::secondary_text).into()
        } else {
            text(t("No chords found in this song.")).style(style::secondary_text).into()
        };
        container(status).center(Length::Fill).into()
    }
}

/// The top edge of the section: dragged up or down, it sets the section's height.
struct ResizeHandle {
    height: f32,
}

impl Program<Message> for ResizeHandle {
    /// Where the drag started on screen, and the height then.
    type State = Option<(f32, f32)>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(bounds) => {
                *state = Some((cursor.position()?.y, self.height));
                Some(Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let (start_y, start_height) = (*state)?;
                let height = (start_height - (position.y - start_y)).clamp(MIN_HEIGHT, MAX_HEIGHT);
                Some(Action::publish(Message::ResizeChordDiagrams(height)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.take()?;
                Some(Action::publish(Message::ChordDiagramsResized).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _: &Self::State, _: &Renderer, _: &Theme, _: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        Vec::new()
    }

    fn mouse_interaction(&self, state: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.is_some() || cursor.is_over(bounds) {
            mouse::Interaction::ResizingVertically
        } else {
            mouse::Interaction::default()
        }
    }
}

/// The row of diagrams.
pub struct ChordDiagrams {
    pub chords: Arc<Vec<ChordSpan>>,
    /// The position each chord's diagram shows: the one chosen in the song, else the first one.
    pub shapes: Arc<Vec<Option<GuitarChord>>>,
    pub position: f64,
}

/// Two clicks on the same diagram closer than this are a double click.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// …and closer than this, in points.
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;

impl Program<Message> for ChordDiagrams {
    /// The last click: when, where, and on which chord. The row may slide under the mouse after it.
    type State = Option<(Instant, Point, usize)>;

    fn update(
        &self,
        last: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event else { return None };
        let position = cursor.position_in(bounds)?;
        // A double click opens the chord first clicked to change it, even if the row slid since.
        let now = Instant::now();
        if let Some((at, first, index)) = last.take()
            && now.duration_since(at) < DOUBLE_CLICK
            && first.distance(position) < DOUBLE_CLICK_DISTANCE
        {
            return Some(Action::publish(Message::Picker(PickerMessage::Open(Some(index)))).and_capture());
        }
        // A click starts its chord playing.
        let layout = Layout::new(bounds.height);
        let focus = ChordDiagramStrip::focus(self.position, &self.chords);
        let index = (focus + f64::from((position.x - bounds.width / 2.0) / layout.pitch())).round();
        let index = usize::try_from(index as i64).ok()?;
        let chord = self.chords.get(index)?;
        *last = Some((now, position, index));
        Some(Action::publish(Message::Mixer(MixerMessage::SeekTo(chord.start))).and_capture())
    }

    fn draw(
        &self,
        _: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let layout = Layout::new(bounds.height);
        let focus = ChordDiagramStrip::focus(self.position, &self.chords);
        // Whole diagrams only: none cut by the edge.
        let room = f64::from((bounds.width / 2.0 - layout.width() / 2.0) / layout.pitch()).floor();
        let colors = Colors::new(theme);
        for (index, offset) in ChordDiagramStrip::visible(focus, self.chords.len(), room) {
            let left = bounds.width / 2.0 + offset as f32 * layout.pitch() - layout.width() / 2.0;
            let alpha = ChordDiagramStrip::opacity(offset) as f32;
            let name = self.chords[index].name().unwrap_or_default();
            let shape = self.shapes.get(index).and_then(Option::as_ref);
            layout.draw(&mut frame, left, &name, shape, offset.abs() < 0.5, &colors.faded(alpha));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }
}

/// The colors of a diagram, from the theme.
#[derive(Clone, Copy)]
pub(crate) struct Colors {
    text: Color,
    secondary: Color,
    accent: Color,
    on_accent: Color,
    background: Color,
}

impl Colors {
    pub(crate) fn new(theme: &Theme) -> Self {
        let palette = theme.extended_palette();
        Self {
            text: palette.background.base.text,
            secondary: style::secondary_color(theme),
            accent: palette.primary.base.color,
            on_accent: palette.primary.base.text,
            background: palette.background.base.color,
        }
    }

    /// The colors of a diagram `alpha` opaque: blended with the background, so a faded diagram fades as a
    /// whole, no string seen through its dots.
    fn faded(&self, alpha: f32) -> Self {
        let blend = |color: Color| {
            let mix = |c: f32, b: f32| c * alpha * color.a + b * (1.0 - alpha * color.a);
            Color::from_rgb(
                mix(color.r, self.background.r),
                mix(color.g, self.background.g),
                mix(color.b, self.background.b),
            )
        };
        Self {
            text: blend(self.text),
            secondary: blend(self.secondary),
            accent: blend(self.accent),
            on_accent: blend(self.on_accent),
            background: self.background,
        }
    }
}

/// Where everything of one diagram goes, from the height it has: its name on top, the open and muted
/// strings, then four frets of six strings.
pub(crate) struct Layout {
    string_gap: f32,
    fret_gap: f32,
    name_height: f32,
    mark_height: f32,
    /// Room at the left for the first fret's number.
    margin: f32,
}

impl Layout {
    pub(crate) fn new(height: f32) -> Self {
        let name_height = height * 0.2;
        let mark_height = height * 0.12;
        let fret_gap = ((height - name_height - mark_height - space::XS) / GuitarChord::FRETS_SHOWN as f32).max(1.0);
        let string_gap = fret_gap * 0.78;
        Self { string_gap, fret_gap, name_height, mark_height, margin: string_gap }
    }

    /// The width of one diagram, its margins on both sides.
    pub(crate) fn width(&self) -> f32 {
        self.string_gap * 5.0 + self.margin * 2.0
    }

    /// From one diagram to the next.
    fn pitch(&self) -> f32 {
        self.width() + self.string_gap * 0.5
    }

    pub(crate) fn grid_top(&self) -> f32 {
        self.name_height + self.mark_height
    }

    pub(crate) fn x(&self, left: f32, string: usize) -> f32 {
        left + self.margin + string as f32 * self.string_gap
    }

    pub(crate) fn y(&self, row: i32) -> f32 {
        self.grid_top() + row as f32 * self.fret_gap
    }

    /// Where a click goes in a diagram drawn at `left`: a string and a row (0 over the nut, 1 to
    /// `GuitarChord::FRETS_SHOWN` on the frets). `None` away from the strings.
    pub(crate) fn hit(&self, left: f32, point: Point) -> Option<(usize, i32)> {
        let string = ((point.x - self.x(left, 0)) / self.string_gap).round();
        if !(0.0..=5.0).contains(&string) || point.y < self.name_height {
            return None;
        }
        if point.y < self.grid_top() {
            return Some((string as usize, 0));
        }
        let row = ((point.y - self.grid_top()) / self.fret_gap).ceil() as i32;
        (1..=GuitarChord::FRETS_SHOWN).contains(&row).then_some((string as usize, row))
    }

    pub(crate) fn draw(
        &self,
        frame: &mut Frame,
        left: f32,
        name: &str,
        shape: Option<&GuitarChord>,
        is_playing: bool,
        colors: &Colors,
    ) {
        let label = |frame: &mut Frame, content: String, at: Point, size: f32, font, color, align_x| {
            frame.fill_text(canvas::Text {
                content,
                position: at,
                color,
                size: size.into(),
                font,
                align_x,
                align_y: iced::alignment::Vertical::Center,
                ..canvas::Text::default()
            });
        };
        let center = iced::widget::text::Alignment::Center;
        let name_font = if is_playing { style::bold() } else { style::semibold() };
        label(
            frame,
            name.to_owned(),
            Point::new(left + self.width() / 2.0, self.name_height / 2.0),
            (self.name_height * 0.72).max(9.0),
            name_font,
            colors.text,
            center,
        );

        let line = (self.fret_gap / 40.0).max(1.0);
        let grid = Path::new(|path| {
            for string in 0..6 {
                path.move_to(Point::new(self.x(left, string), self.y(0)));
                path.line_to(Point::new(self.x(left, string), self.y(GuitarChord::FRETS_SHOWN)));
            }
            for row in 0..=GuitarChord::FRETS_SHOWN {
                path.move_to(Point::new(self.x(left, 0), self.y(row)));
                path.line_to(Point::new(self.x(left, 5), self.y(row)));
            }
        });
        frame.stroke(&grid, Stroke::default().with_color(colors.secondary).with_width(line));

        let Some(chord) = shape else {
            // No shape for this chord: its name only.
            let at = Point::new(left + self.width() / 2.0, self.y(2));
            label(frame, "?".to_owned(), at, self.fret_gap * 1.4, style::semibold(), colors.secondary, center);
            return;
        };
        let x0 = self.x(left, 0);
        let x5 = self.x(left, 5);
        if chord.first_fret == 1 {
            // The nut.
            frame.fill_rectangle(
                Point::new(x0 - line / 2.0, self.y(0) - line * 4.0),
                Size::new(x5 - x0 + line, line * 4.0),
                colors.text,
            );
        } else {
            let at = Point::new(x0 - self.string_gap * 0.35, (self.y(0) + self.y(1)) / 2.0);
            let size = (self.fret_gap * 0.42).max(8.0);
            let right = iced::widget::text::Alignment::Right;
            label(frame, format!("{}fr", chord.first_fret), at, size, style::FONT, colors.secondary, right);
        }

        let radius = self.string_gap.min(self.fret_gap) * 0.4;
        let finger_size = (radius * 1.15).max(7.0);
        // Open and muted strings over the nut.
        let mark = (self.mark_height * 0.32).min(radius * 0.8);
        for (string, &fret) in chord.frets.iter().enumerate().filter(|(_, fret)| **fret <= 0) {
            let at = Point::new(self.x(left, string), self.grid_top() - self.mark_height / 2.0 - line * 2.0);
            if fret == 0 {
                frame.stroke(&Path::circle(at, mark), Stroke::default().with_color(colors.text).with_width(line * 1.5));
            } else {
                let cross = Path::new(|path| {
                    path.move_to(Point::new(at.x - mark, at.y - mark));
                    path.line_to(Point::new(at.x + mark, at.y + mark));
                    path.move_to(Point::new(at.x + mark, at.y - mark));
                    path.line_to(Point::new(at.x - mark, at.y + mark));
                });
                frame.stroke(&cross, Stroke::default().with_color(colors.secondary).with_width(line * 1.5));
            }
        }

        // Barres, then the other fingers.
        let finger = |frame: &mut Frame, finger: i32, at: Point| {
            if finger > 0 {
                label(frame, finger.to_string(), at, finger_size, style::semibold(), colors.on_accent, center);
            }
        };
        let mut barred = [false; 6];
        for &barre in &chord.barres {
            let Some(strings) = chord.barre_strings(barre) else { continue };
            let row_y = (self.y(barre - 1) + self.y(barre)) / 2.0;
            let (first, last) = (*strings.start(), *strings.end());
            let top_left = Point::new(self.x(left, first) - radius, row_y - radius);
            let size = Size::new(self.x(left, last) - self.x(left, first) + radius * 2.0, radius * 2.0);
            frame.fill(&Path::rounded_rectangle(top_left, size, radius.into()), colors.accent);
            for string in strings {
                if chord.frets[string] == barre {
                    barred[string] = true;
                }
            }
            finger(frame, chord.fingers[first], Point::new(self.x(left, first), row_y));
        }
        for (string, &fret) in chord.frets.iter().enumerate() {
            if fret <= 0 || barred[string] {
                continue;
            }
            let at = Point::new(self.x(left, string), (self.y(fret - 1) + self.y(fret)) / 2.0);
            frame.fill(&Path::circle(at, radius), colors.accent);
            finger(frame, chord.fingers[string], at);
        }
    }
}
