//! The menu a right click opens on a widget, at the mouse, as on the Mac. iced has none: this one wraps any
//! widget and draws its items with iced's own menu, the one under its pick lists, so it goes over
//! everything and stays in the window. A click elsewhere, a scroll, or Escape closes it.

use crate::style;
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, key::Named};
use iced::overlay::menu;
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

const WIDTH: f32 = 260.0;

/// One line of the menu.
#[derive(Clone)]
pub struct Item<Message> {
    label: String,
    message: Message,
}

impl<Message> Item<Message> {
    pub fn new(label: impl Into<String>, message: Message) -> Self {
        Self { label: label.into(), message }
    }
}

impl<Message> std::fmt::Display for Item<Message> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub struct ContextMenu<'a, Message> {
    content: Element<'a, Message, Theme, Renderer>,
    items: Vec<Item<Message>>,
    class: menu::StyleFn<'a, Theme>,
}

/// Wraps `content`: a right click on it opens a menu with these items.
pub fn context_menu<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    items: Vec<Item<Message>>,
) -> ContextMenu<'a, Message> {
    ContextMenu { content: content.into(), items, class: Box::new(style::context_menu) }
}

#[derive(Default)]
struct State {
    /// Where the menu is, from the widget's corner, while it is open.
    open: Option<Vector>,
    hovered: Option<usize>,
    menu: menu::State,
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for ContextMenu<'_, Message> {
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
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        let state = tree.state.downcast_mut::<State>();
        let was_open = state.open.is_some();
        let closes = match event {
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. }) => true,
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => *key == keyboard::Key::Named(Named::Escape),
            _ => false,
        };
        if was_open && closes {
            state.open = None;
            shell.request_redraw();
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) = event {
            if !self.items.is_empty()
                && let Some(position) = cursor.position_over(layout.bounds())
            {
                state.open = Some(position - layout.position());
                state.hovered = None;
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        } else if was_open && closes {
            // This click only closes the menu.
            shell.capture_event();
            return;
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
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
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let State { open, hovered, menu } = tree.state.downcast_mut::<State>();
        let Some(offset) = *open else {
            return self.content.as_widget_mut().overlay(
                &mut tree.children[0],
                layout,
                renderer,
                viewport,
                translation,
            );
        };
        let position: Point = layout.position() + offset + translation;
        let choose = move |item: Item<Message>| {
            *open = None;
            item.message
        };
        Some(
            menu::Menu::new(menu, &self.items, hovered, choose, None, &self.class)
                .width(WIDTH)
                .padding([style::space::SM, style::space::MD])
                .text_size(style::size::CALLOUT)
                .overlay(position, *viewport, 0.0, Length::Shrink),
        )
    }
}

impl<'a, Message: Clone + 'a> From<ContextMenu<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(widget: ContextMenu<'a, Message>) -> Self {
        Element::new(widget)
    }
}
