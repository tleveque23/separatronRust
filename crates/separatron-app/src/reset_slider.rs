//! A slider that a double-click puts back at its usual value, as on the Mac (`ResettingSlider`), with an
//! optional mark at that value above and below the rail. iced's `mouse_area` never sees a double-click on a
//! slider: the slider takes every press. This widget looks at the presses first, lets the slider have the
//! first click and keeps the second.

use crate::style;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, mouse, overlay};
use iced::{Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme, Vector};

/// The slider's handle (`style::slider`): its centre runs from half its width to the width less half.
const HANDLE: f32 = 14.0;
/// Room above and below the slider for the mark.
const MARK: f32 = 3.0;

pub struct ResetSlider<'a, Message> {
    content: Element<'a, Message, Theme, Renderer>,
    on_reset: Message,
    /// Where the mark goes, 0 (left) to 1 (right), if any.
    mark: Option<f32>,
}

/// Wraps `slider`: a double-click sends `on_reset`.
pub fn reset_slider<'a, Message: Clone + 'a>(
    slider: impl Into<Element<'a, Message, Theme, Renderer>>,
    on_reset: Message,
) -> ResetSlider<'a, Message> {
    ResetSlider { content: slider.into(), on_reset, mark: None }
}

impl<Message> ResetSlider<'_, Message> {
    /// A short line above and below the rail at `fraction` of the way (where the reset value is).
    pub fn mark(mut self, fraction: f32) -> Self {
        self.mark = Some(fraction.clamp(0.0, 1.0));
        self
    }

    fn padding(&self) -> Padding {
        if self.mark.is_some() { Padding::ZERO.top(MARK).bottom(MARK) } else { Padding::ZERO }
    }
}

#[derive(Default)]
struct State {
    last_click: Option<mouse::Click>,
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for ResetSlider<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let padding = self.padding();
        layout::padded(limits, Length::Shrink, Length::Shrink, padding, |limits| {
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        })
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], child(layout), renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(position) = cursor.position_over(layout.bounds())
        {
            let state = tree.state.downcast_mut::<State>();
            let click = mouse::Click::new(position, mouse::Button::Left, state.last_click);
            state.last_click = Some(click);
            if click.kind() == mouse::click::Kind::Double {
                shell.publish(self.on_reset.clone());
                shell.capture_event();
                return;
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            child(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let slider = child(layout);
        if let Some(fraction) = self.mark {
            let bounds = slider.bounds();
            let x = bounds.x + HANDLE / 2.0 + fraction * (bounds.width - HANDLE) - 0.5;
            let color = style::slider_mark(theme);
            let outer = layout.bounds();
            for y in [outer.y, bounds.y + bounds.height] {
                renderer
                    .fill_quad(Quad { bounds: Rectangle { x, y, width: 1.0, height: MARK }, ..Quad::default() }, color);
            }
        }
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, slider, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], child(layout), cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], child(layout), renderer, viewport, translation)
    }
}

fn child(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().expect("the slider's layout")
}

impl<'a, Message: Clone + 'a> From<ResetSlider<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(widget: ResetSlider<'a, Message>) -> Self {
        Element::new(widget)
    }
}
