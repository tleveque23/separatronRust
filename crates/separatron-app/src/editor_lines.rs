//! The lines of the lyrics editor in one widget, like the Mac app's `LyricsEditor`: the words as they
//! are sung, each chord over the letter it starts on, + to add one. A click on the words puts the caret
//! where it was clicked. A chord is clicked to change it, or dragged anywhere: onto a letter of a word,
//! after a line, or before the first line; a bar shows where it would go. The line being typed in is a
//! text editor in the same place, which this widget draws (words, caret, selection), so nothing moves.

use crate::Message;
use crate::lyrics_editor::EditorMessage;
use crate::style::{self, radius, space};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self as core_text, Paragraph as _, Renderer as _};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse};
use iced::widget::button;
use iced::{
    Background, Border, Color, Element, Event, Font, Length, Padding, Pixels, Point, Rectangle, Shadow, Size, Theme,
    Vector, alignment, font,
};
use separatron_core::{ChordId, ChordPlace, LineId};
use unicode_segmentation::UnicodeSegmentation;

pub const WORD_SIZE: f32 = 22.0;
const CHORD_SIZE: f32 = 16.0;
const CHIP_H: f32 = 24.0;
/// The room over a line of words for its chords.
pub const BAND: f32 = 28.0;
const TEXT_LH: f32 = 32.0;
/// A line of words with its chords over it: the line height of the words.
pub const SLOT: f32 = BAND + TEXT_LH;
const CHIP_TOP: f32 = 2.0;
const ROW_GAP: f32 = space::MD;
/// How far a chord moves before it is dragged rather than clicked.
const DRAG_START: f32 = space::XS;

/// A chord as the widget shows it.
pub struct Chip {
    pub id: ChordId,
    pub name: String,
    pub valid: bool,
    pub open: bool,
}

/// A line of words with its chords.
pub struct Line {
    pub id: LineId,
    /// The words as shown: as typed while they are typed.
    pub text: String,
    /// Its chords, with the word and the letter each starts on.
    pub chords: Vec<(Chip, usize, usize)>,
    pub trailing: Vec<Chip>,
    /// While its words are typed: the caret and the other end of the selection, in bytes.
    pub typing: Option<(usize, Option<usize>)>,
}

pub struct Lines<'a> {
    intro: Vec<Chip>,
    lines: Vec<Line>,
    /// Where the open chord's panel goes: under the intro (`None`) or under a line.
    panel_under: Option<Option<usize>>,
    editor: Element<'a, Message>,
    panel: Element<'a, Message>,
}

/// The editor's lines. `editor` is the text editor of the line being typed in; `panel` the open
/// chord's controls, shown under the intro (`None`) or a line.
pub fn lines<'a>(
    intro: Vec<Chip>,
    lines: Vec<Line>,
    editor: Option<Element<'a, Message>>,
    panel: Option<(Option<usize>, Element<'a, Message>)>,
) -> Lines<'a> {
    let (panel_under, panel) = match panel {
        Some((under, panel)) => (Some(under), panel),
        None => (None, iced::widget::Space::new().into()),
    };
    Lines { intro, lines, panel_under, editor: editor.unwrap_or_else(|| iced::widget::Space::new().into()), panel }
}

#[derive(Default)]
struct State {
    geo: Geometry,
    /// The word under the pointer (line, word), for its +.
    hovered: Option<(usize, usize)>,
    hovered_chip: Option<ChordId>,
    press: Option<Press>,
    /// Where each line starts, as last told to the app.
    published: Vec<f32>,
}

/// A chord pressed, and dragged once it has moved.
struct Press {
    id: ChordId,
    /// The pointer from the chord's top left.
    grab: Vector,
    start: Point,
    at: Point,
    dragging: bool,
    /// Where it would go, and where the bar showing it is.
    target: Option<(ChordPlace, Point)>,
}

#[derive(Default)]
struct Geometry {
    width: f32,
    intro: Vec<ChipBox>,
    intro_plus: Rectangle,
    intro_bounds: Rectangle,
    rows: Vec<RowBox>,
    plus: Option<Paragraph>,
}

struct ChipBox {
    id: ChordId,
    bounds: Rectangle,
    label: Paragraph,
    valid: bool,
    open: bool,
}

struct RowBox {
    id: LineId,
    top: f32,
    height: f32,
    text: Paragraph,
    runs: Vec<RunBox>,
    words: Vec<WordBox>,
    chips: Vec<ChipBox>,
    /// + after the line; none on a blank line.
    plus: Option<Rectangle>,
    /// + over each word without a chord.
    word_plus: Vec<Option<Rectangle>>,
    typing: Option<(usize, Option<usize>)>,
}

struct RunBox {
    /// The top of its slot, chords and words.
    top: f32,
    x_end: f32,
}

struct WordBox {
    run: usize,
    /// Where each letter starts.
    letters: Vec<f32>,
    x_end: f32,
}

impl RowBox {
    fn is_blank(&self) -> bool {
        self.words.is_empty()
    }

    fn origin(&self) -> Point {
        Point::new(0.0, self.top + BAND / 2.0)
    }

    /// The words' part of the row, where a click types.
    fn text_area(&self, width: f32) -> Rectangle {
        Rectangle::new(Point::new(0.0, self.top + BAND - space::XS), Size::new(width, self.height - BAND + space::XS))
    }
}

fn semibold() -> Font {
    Font { weight: font::Weight::Semibold, ..Font::DEFAULT }
}

fn paragraph(content: &str, size: f32, line_height: f32, font: Font, width: f32) -> Paragraph {
    Paragraph::with_text(core_text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: Pixels(size),
        line_height: core_text::LineHeight::Absolute(Pixels(line_height)),
        font,
        align_x: core_text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: core_text::Shaping::Advanced,
        wrapping: core_text::Wrapping::Word,
    })
}

/// The line of a paragraph a byte is on, and how far along it is.
fn caret_at(text: &Paragraph, byte: usize) -> (usize, f32) {
    let mut last = (0, 0.0);
    for (index, run) in text.buffer().layout_runs().enumerate() {
        for glyph in run.glyphs {
            if glyph.start <= byte && byte < glyph.end {
                let part = (byte - glyph.start) as f32 / (glyph.end - glyph.start).max(1) as f32;
                return (index, glyph.x + glyph.w * part);
            }
        }
        last = (index, run.line_w);
    }
    last
}

/// The words of a text with where they start, in bytes: as `LyricsEdit::words` splits them.
fn word_starts(text: &str) -> Vec<(usize, &str)> {
    text.split_whitespace().map(|word| (word.as_ptr() as usize - text.as_ptr() as usize, word)).collect()
}

fn chip_box(chip: &Chip, at: Point) -> ChipBox {
    let name = if chip.name.is_empty() { " " } else { chip.name.as_str() };
    let label = paragraph(name, CHORD_SIZE, CHIP_H, semibold(), f32::INFINITY);
    let width = label.min_width() + 2.0 * space::XS;
    ChipBox {
        id: chip.id,
        bounds: Rectangle::new(at, Size::new(width, CHIP_H)),
        label,
        valid: chip.valid,
        open: chip.open,
    }
}

fn chip_width(chip: &Chip) -> f32 {
    chip_box(chip, Point::ORIGIN).bounds.width
}

impl Lines<'_> {
    fn measure(&self, width: f32, plus_width: f32) -> Geometry {
        let mut geo = Geometry { width, ..Geometry::default() };
        // The chords before the first line, then + to add one.
        let (mut x, mut y) = (0.0, 0.0);
        for chip in &self.intro {
            let w = chip_width(chip);
            if x > 0.0 && x + w > width {
                (x, y) = (0.0, y + CHIP_H + space::SM);
            }
            geo.intro.push(chip_box(chip, Point::new(x, y)));
            x += w + space::LG;
        }
        if x > 0.0 && x + plus_width > width {
            (x, y) = (0.0, y + CHIP_H + space::SM);
        }
        geo.intro_plus = Rectangle::new(Point::new(x, y), Size::new(plus_width, CHIP_H));
        geo.intro_bounds = Rectangle::new(Point::ORIGIN, Size::new(width, y + CHIP_H));
        let mut top = y + CHIP_H + space::XL;
        for line in &self.lines {
            let words = word_starts(&line.text);
            // The chords after the line, and its +, go after its last word.
            let after: f32 = line.trailing.iter().map(|chip| chip_width(chip) + space::SM).sum::<f32>()
                + if words.is_empty() { 0.0 } else { plus_width + space::LG };
            let text_width = (width - after).max(width / 2.0);
            let text = paragraph(&line.text, WORD_SIZE, SLOT, Font::DEFAULT, text_width);
            let mut runs: Vec<RunBox> =
                text.buffer().layout_runs().map(|run| RunBox { top: top + run.line_top, x_end: run.line_w }).collect();
            if runs.is_empty() {
                runs.push(RunBox { top, x_end: 0.0 });
            }
            let height = runs.len() as f32 * SLOT;
            let word_boxes: Vec<WordBox> = words
                .iter()
                .map(|(start, word)| {
                    let run = caret_at(&text, *start).0;
                    let letters =
                        word.grapheme_indices(true).map(|(offset, _)| caret_at(&text, start + offset).1).collect();
                    let end = caret_at(&text, start + word.len());
                    let x_end = if end.0 == run { end.1 } else { runs[run.min(runs.len() - 1)].x_end };
                    WordBox { run: run.min(runs.len() - 1), letters, x_end }
                })
                .collect();
            let mut chips = Vec::new();
            // Chords on the same word or close by push the next ones right.
            let mut right: Option<(usize, f32)> = None;
            for (chip, word, letter) in &line.chords {
                let Some(target) = word_boxes.get(*word) else { continue };
                let x = target.letters.get(*letter).or(target.letters.first()).copied().unwrap_or(0.0);
                let x = match right {
                    Some((run, end)) if run == target.run => x.max(end + space::XS),
                    _ => x,
                };
                let chip_box = chip_box(chip, Point::new(x, runs[target.run].top + CHIP_TOP));
                right = Some((target.run, chip_box.bounds.x + chip_box.bounds.width));
                chips.push(chip_box);
            }
            let last = runs.len() - 1;
            let mut x = runs[last].x_end + space::LG;
            if let Some((run, end)) = right
                && run == last
            {
                x = x.max(end + space::SM);
            }
            for chip in &line.trailing {
                let chip_box = chip_box(chip, Point::new(x, runs[last].top + CHIP_TOP));
                x += chip_box.bounds.width + space::SM;
                chips.push(chip_box);
            }
            let plus = (!words.is_empty())
                .then(|| Rectangle::new(Point::new(x, runs[last].top + CHIP_TOP), Size::new(plus_width, CHIP_H)));
            let word_plus = word_boxes
                .iter()
                .enumerate()
                .map(|(number, word)| {
                    (!line.chords.iter().any(|(_, on, _)| *on == number)).then(|| {
                        let x = word.letters.first().copied().unwrap_or(0.0);
                        Rectangle::new(Point::new(x, runs[word.run].top + CHIP_TOP), Size::new(plus_width, CHIP_H))
                    })
                })
                .collect();
            geo.rows.push(RowBox {
                id: line.id,
                top,
                height,
                text,
                runs,
                words: word_boxes,
                chips,
                plus,
                word_plus,
                typing: line.typing,
            });
            top += height + ROW_GAP;
        }
        geo
    }
}

impl Geometry {
    fn chips(&self) -> impl Iterator<Item = &ChipBox> {
        self.intro.iter().chain(self.rows.iter().flat_map(|row| &row.chips))
    }

    fn chip_at(&self, point: Point) -> Option<&ChipBox> {
        self.chips().find(|chip| chip.bounds.contains(point))
    }

    /// The word under a point, for its +.
    fn word_at(&self, point: Point) -> Option<(usize, usize)> {
        self.rows.iter().enumerate().find_map(|(index, row)| {
            row.words.iter().enumerate().find_map(|(number, word)| {
                let top = row.runs[word.run].top;
                let left = word.letters.first().copied().unwrap_or(0.0) - space::XS;
                let area = Rectangle::new(Point::new(left, top), Size::new(word.x_end - left + space::XS, SLOT));
                area.contains(point).then_some((index, number))
            })
        })
    }

    /// The + under a point that is shown: before the first line, after a line, or over the hovered word.
    fn plus_at(&self, point: Point, hovered: Option<(usize, usize)>) -> Option<EditorMessage> {
        if self.intro_plus.contains(point) {
            return Some(EditorMessage::Add(None, None));
        }
        for (index, row) in self.rows.iter().enumerate() {
            if row.plus.is_some_and(|plus| plus.contains(point)) {
                return Some(EditorMessage::Add(Some(index), None));
            }
            if let Some((line, word)) = hovered
                && line == index
                && row.word_plus.get(word).copied().flatten().is_some_and(|plus| plus.contains(point))
            {
                return Some(EditorMessage::Add(Some(index), Some(word)));
            }
        }
        None
    }

    /// Where a chord whose top left is at `at` would go: the letter its left edge is over (the next
    /// word's start over a space), after the line past its last word, or before the first line. The
    /// point is where the bar showing it goes.
    fn place_for(&self, at: Point) -> Option<(ChordPlace, Point)> {
        let x = at.x + space::XS / 2.0;
        let middle = at.y + CHIP_H / 2.0;
        let distance = |top: f32, bottom: f32| {
            if middle < top {
                top - middle
            } else if middle > bottom {
                middle - bottom
            } else {
                0.0
            }
        };
        let intro = distance(self.intro_bounds.y, self.intro_bounds.y + self.intro_bounds.height);
        let nearest = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.is_blank())
            .map(|(index, row)| (index, distance(row.top, row.top + row.height)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if nearest.is_none_or(|(_, far)| intro < far) {
            if intro > BAND * 2.0 {
                return None;
            }
            let end = self.intro.last().map_or(0.0, |chip| chip.bounds.x + chip.bounds.width + space::SM);
            return Some((ChordPlace::Intro, Point::new(end, self.intro_bounds.y)));
        }
        let (line, far) = nearest?;
        if far > BAND * 2.0 {
            return None;
        }
        let row = &self.rows[line];
        let run = (((middle - row.top) / SLOT).floor().max(0.0) as usize).min(row.runs.len() - 1);
        let top = row.runs[run].top + CHIP_TOP;
        let in_run: Vec<usize> = (0..row.words.len()).filter(|word| row.words[*word].run == run).collect();
        let after = Some((ChordPlace::After { line }, Point::new(row.runs[run].x_end + space::LG, top)));
        let Some(first) = in_run.first().copied() else { return after };
        if run == row.runs.len() - 1 && x > row.runs[run].x_end + space::SM {
            return after;
        }
        let mut word = in_run.iter().rev().copied().find(|word| row.words[*word].letters[0] <= x).unwrap_or(first);
        let letters = &row.words[word].letters;
        let mut letter = letters.iter().rposition(|start| *start <= x).unwrap_or(0);
        if x > row.words[word].x_end
            && let Some(next) = in_run.iter().copied().find(|next| *next > word)
        {
            word = next;
            letter = 0;
        }
        Some((ChordPlace::Word { line, word, letter }, Point::new(row.words[word].letters[letter], top)))
    }
}

fn editor_message(message: EditorMessage) -> Message {
    Message::Editor(message)
}

impl Widget<Message, Theme, iced::Renderer> for Lines<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.editor), Tree::new(&self.panel)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.editor, &self.panel]);
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width;
        let plus = paragraph("+", CHORD_SIZE, CHIP_H, Font::DEFAULT, f32::INFINITY);
        let plus_width = plus.min_width() + 2.0 * space::XS;
        let mut geo = self.measure(width, plus_width);
        geo.plus = Some(plus);
        // The panel of the open chord goes under its row, and the rows after it go down.
        let mut panel = layout::Node::new(Size::ZERO);
        if let Some(under) = self.panel_under {
            let limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
            panel = self.panel.as_widget_mut().layout(&mut tree.children[1], renderer, &limits);
            let (top, from) = match under {
                None => (geo.intro_bounds.y + geo.intro_bounds.height + space::SM, 0),
                Some(line) => {
                    let row = &geo.rows[line];
                    (row.top + row.height + space::SM, line + 1)
                }
            };
            panel.move_to_mut(Point::new(0.0, top));
            let shift = panel.size().height + space::SM;
            for row in &mut geo.rows[from..] {
                row.top += shift;
                for run in &mut row.runs {
                    run.top += shift;
                }
                for chip in &mut row.chips {
                    chip.bounds.y += shift;
                }
                for plus in row.plus.iter_mut().chain(row.word_plus.iter_mut().flatten()) {
                    plus.y += shift;
                }
            }
        }
        let mut editor = layout::Node::new(Size::ZERO);
        if let Some(row) = geo.rows.iter().find(|row| row.typing.is_some()) {
            let size = row.text.bounds();
            let limits = layout::Limits::new(Size::ZERO, Size::new(size.width, row.height));
            editor = self.editor.as_widget_mut().layout(&mut tree.children[0], renderer, &limits);
            editor.move_to_mut(Point::new(0.0, row.top));
        }
        let height = geo
            .rows
            .last()
            .map_or(geo.intro_bounds.height, |row| row.top + row.height)
            .max(panel.bounds().y + panel.bounds().height);
        let state = tree.state.downcast_mut::<State>();
        state.geo = geo;
        layout::Node::with_children(Size::new(width, height), vec![editor, panel])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        operation.container(None, layout.bounds());
        let mut children = layout.children();
        let (editor, panel) = (children.next().unwrap(), children.next().unwrap());
        let (first, second) = tree.children.split_at_mut(1);
        operation.traverse(&mut |operation| {
            self.editor.as_widget_mut().operate(&mut first[0], editor, renderer, operation);
            self.panel.as_widget_mut().operate(&mut second[0], panel, renderer, operation);
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let origin = Vector::new(bounds.x, bounds.y);
        let mut children = layout.children();
        let (editor_layout, panel_layout) = (children.next().unwrap(), children.next().unwrap());
        let state = tree.state.downcast_mut::<State>();
        let point = cursor.position().map(|point| point - origin);
        match event {
            Event::Window(iced::window::Event::RedrawRequested(_)) => {
                // The app keeps the editor where the lyrics were, and the lyrics where the editor was.
                let tops: Vec<f32> = state.geo.rows.iter().map(|row| bounds.y + row.top).collect();
                if tops != state.published {
                    state.published.clone_from(&tops);
                    shell.publish(editor_message(EditorMessage::LineTops(tops)));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(press), Some(point)) = (state.press.as_mut(), point) {
                    press.at = point;
                    if !press.dragging && press.start.distance(point) > DRAG_START {
                        press.dragging = true;
                    }
                    if press.dragging {
                        press.target = state.geo.place_for(point - press.grab);
                        shell.request_redraw();
                        shell.capture_event();
                        return;
                    }
                }
                let inside = point.filter(|point| cursor.is_over(bounds) || bounds.contains(*point + origin));
                let hovered = inside.and_then(|point| state.geo.word_at(point));
                let chip = inside.and_then(|point| state.geo.chip_at(point).map(|chip| chip.id));
                if hovered != state.hovered || chip != state.hovered_chip {
                    state.hovered = hovered;
                    state.hovered_chip = chip;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(press) = state.press.take() {
                    if press.dragging {
                        if let Some((place, _)) = press.target {
                            shell.publish(editor_message(EditorMessage::Move(press.id, place)));
                        }
                    } else {
                        shell.publish(editor_message(EditorMessage::Open(press.id)));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) && !cursor.is_over(panel_layout.bounds()) =>
            {
                if let Some(point) = point {
                    if let Some(chip) = state.geo.chip_at(point) {
                        let grab = point - chip.bounds.position();
                        state.press =
                            Some(Press { id: chip.id, grab, start: point, at: point, dragging: false, target: None });
                        shell.capture_event();
                        return;
                    }
                    if let Some(message) = state.geo.plus_at(point, state.hovered) {
                        shell.publish(editor_message(message));
                        shell.capture_event();
                        return;
                    }
                    let width = state.geo.width;
                    if let Some(row) = state.geo.rows.iter().find(|row| row.text_area(width).contains(point))
                        && row.typing.is_none()
                    {
                        let caret = if row.is_blank() {
                            0
                        } else {
                            let origin = row.origin();
                            let byte =
                                row.text.hit_test(Point::new(point.x - origin.x, point.y - origin.y)).map_or(
                                    row.text.buffer().lines.first().map_or(0, |line| line.text().len()),
                                    |hit| hit.cursor(),
                                );
                            let content = row.text.buffer().lines.first().map_or("", |line| line.text());
                            content.get(..byte.min(content.len())).map_or(0, |before| before.graphemes(true).count())
                        };
                        shell.publish(editor_message(EditorMessage::Type(row.id, Some(caret))));
                        shell.capture_event();
                        return;
                    }
                }
            }
            _ => {}
        }
        let (first, second) = tree.children.split_at_mut(1);
        self.editor.as_widget_mut().update(
            &mut first[0],
            event,
            editor_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        self.panel.as_widget_mut().update(
            &mut second[0],
            event,
            panel_layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        if state.press.as_ref().is_some_and(|press| press.dragging) {
            return mouse::Interaction::Grabbing;
        }
        let bounds = layout.bounds();
        let mut children = layout.children();
        let (editor, panel) = (children.next().unwrap(), children.next().unwrap());
        if cursor.is_over(panel.bounds()) {
            return self.panel.as_widget().mouse_interaction(&tree.children[1], panel, cursor, viewport, renderer);
        }
        if let Some(point) = cursor.position_in(bounds) {
            if state.geo.chip_at(point).is_some() {
                return mouse::Interaction::Grab;
            }
            if state.geo.plus_at(point, state.hovered).is_some() {
                return mouse::Interaction::Pointer;
            }
            if state.geo.rows.iter().any(|row| row.text_area(state.geo.width).contains(point)) {
                return mouse::Interaction::Text;
            }
        }
        self.editor.as_widget().mouse_interaction(&tree.children[0], editor, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let geo = &state.geo;
        let bounds = layout.bounds();
        let origin = Vector::new(bounds.x, bounds.y);
        let palette = theme.extended_palette();
        let text_color = theme.palette().text;
        let dragged = state.press.as_ref().filter(|press| press.dragging).map(|press| press.id);
        for row in &geo.rows {
            let at = row.origin() + origin;
            if let Some((caret, selection)) = row.typing {
                // The line being typed in, on a light fill.
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(
                            Point::new(bounds.x - space::SM, bounds.y + row.top),
                            Size::new(geo.width + 2.0 * space::SM, row.height),
                        ),
                        border: Border {
                            color: palette.primary.base.color.scale_alpha(0.5),
                            width: 1.0,
                            radius: radius::SMALL.into(),
                        },
                        ..Quad::default()
                    },
                    Background::Color(palette.background.weak.color.scale_alpha(0.5)),
                );
                let text_top = |run: usize| bounds.y + row.runs[run].top + BAND + (TEXT_LH - WORD_SIZE * 1.25) / 2.0;
                if let Some(other) = selection.filter(|other| *other != caret) {
                    let (from, to) = (caret.min(other), caret.max(other));
                    let (start_run, start_x) = caret_at(&row.text, from);
                    let (end_run, end_x) = caret_at(&row.text, to);
                    for (run, line) in row.runs.iter().enumerate().take(end_run + 1).skip(start_run) {
                        let left = if run == start_run { start_x } else { 0.0 };
                        let right = if run == end_run { end_x } else { line.x_end };
                        renderer.fill_quad(
                            Quad {
                                bounds: Rectangle::new(
                                    Point::new(bounds.x + left, text_top(run)),
                                    Size::new((right - left).max(1.0), WORD_SIZE * 1.25),
                                ),
                                ..Quad::default()
                            },
                            Background::Color(palette.primary.weak.color.scale_alpha(0.6)),
                        );
                    }
                }
                renderer.fill_paragraph(&row.text, at, text_color, *viewport);
                let (run, x) = caret_at(&row.text, caret);
                renderer.fill_quad(
                    Quad {
                        bounds: Rectangle::new(
                            Point::new(bounds.x + x, text_top(run)),
                            Size::new(1.5, WORD_SIZE * 1.25),
                        ),
                        ..Quad::default()
                    },
                    Background::Color(text_color),
                );
            } else if row.is_blank() {
                // A blank line is a paragraph break.
                renderer.fill_text(
                    core_text::Text {
                        content: "¶".to_owned(),
                        bounds: Size::new(f32::INFINITY, SLOT),
                        size: Pixels(WORD_SIZE),
                        line_height: core_text::LineHeight::Absolute(Pixels(SLOT)),
                        font: Font::DEFAULT,
                        align_x: core_text::Alignment::Default,
                        align_y: alignment::Vertical::Top,
                        shaping: core_text::Shaping::Basic,
                        wrapping: core_text::Wrapping::None,
                    },
                    at,
                    text_color.scale_alpha(0.25),
                    *viewport,
                );
            } else {
                renderer.fill_paragraph(&row.text, at, text_color, *viewport);
            }
        }
        let mut children = layout.children();
        let (editor, panel) = (children.next().unwrap(), children.next().unwrap());
        self.editor.as_widget().draw(&tree.children[0], renderer, theme, style, editor, cursor, viewport);
        self.panel.as_widget().draw(&tree.children[1], renderer, theme, style, panel, cursor, viewport);
        let draw_chip = |renderer: &mut iced::Renderer, chip: &ChipBox, at: Rectangle, alpha: f32, shadow: bool| {
            let status =
                if state.hovered_chip == Some(chip.id) { button::Status::Hovered } else { button::Status::Active };
            let look = style::chip(theme, status, chip.open);
            renderer.fill_quad(
                Quad {
                    bounds: at,
                    border: look.border,
                    shadow: if shadow {
                        Shadow { color: Color::BLACK.scale_alpha(0.3), offset: Vector::new(0.0, 2.0), blur_radius: 6.0 }
                    } else {
                        Shadow::default()
                    },
                    ..Quad::default()
                },
                look.background.unwrap_or(Background::Color(Color::TRANSPARENT)).scale_alpha(alpha),
            );
            let color = if chip.valid || chip.label.buffer().lines.first().is_some_and(|line| line.text() == " ") {
                crate::chord_lane::chord_color(theme)
            } else {
                theme.palette().danger
            };
            renderer.fill_paragraph(
                &chip.label,
                Point::new(at.x + space::XS, at.y),
                color.scale_alpha(alpha),
                Rectangle::INFINITE,
            );
        };
        for chip in geo.chips() {
            let alpha = if dragged == Some(chip.id) { 0.3 } else { 1.0 };
            draw_chip(renderer, chip, chip.bounds + origin, alpha, false);
        }
        // The + buttons: before the first line, after each line, and over the word under the pointer.
        if let Some(plus) = &geo.plus {
            let mut pluses = vec![geo.intro_plus];
            pluses.extend(geo.rows.iter().filter_map(|row| row.plus));
            if let Some((line, word)) = state.hovered
                && dragged.is_none()
                && let Some(Some(over)) = geo.rows.get(line).and_then(|row| row.word_plus.get(word))
            {
                pluses.push(*over);
            }
            for at in pluses {
                renderer.fill_paragraph(
                    plus,
                    Point::new(bounds.x + at.x + space::XS, bounds.y + at.y),
                    text_color.scale_alpha(0.5),
                    *viewport,
                );
            }
        }
        // The chord being dragged, over everything, and the bar where it would go.
        if let Some(press) = state.press.as_ref().filter(|press| press.dragging)
            && let Some(chip) = geo.chips().find(|chip| chip.id == press.id)
        {
            renderer.with_layer(Rectangle::INFINITE, |renderer| {
                if let Some((_, marker)) = press.target {
                    renderer.fill_quad(
                        Quad {
                            bounds: Rectangle::new(
                                Point::new(bounds.x + marker.x - space::XS / 2.0, bounds.y + marker.y),
                                Size::new(space::XS / 2.0, CHIP_H),
                            ),
                            border: Border { radius: 1.0.into(), ..Border::default() },
                            ..Quad::default()
                        },
                        Background::Color(palette.primary.base.color),
                    );
                }
                let at = press.at - press.grab + origin;
                draw_chip(renderer, chip, Rectangle::new(at, chip.bounds.size()), 1.0, true);
            });
        }
    }
}

impl<'a> From<Lines<'a>> for Element<'a, Message> {
    fn from(lines: Lines<'a>) -> Self {
        Element::new(lines)
    }
}

/// The padding of the line's text editor: its words where this widget draws them.
pub fn editor_padding() -> Padding {
    Padding { top: BAND / 2.0, right: 0.0, bottom: 0.0, left: 0.0 }
}
