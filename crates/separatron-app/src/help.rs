//! Help > Separatron Help (F1): every feature, in English or French (`help/en.md`, `help/fr.md`),
//! and Help > Keyboard Shortcuts (Ctrl/⌘ /): the shortcuts of every menu, read from the menus
//! themselves. Help > What's New in Separatron: what this version brings (`whats_new/en.md`, `fr.md`,
//! rewritten for each version from `docs/release-notes/`), opened by itself at the first launch of a newer
//! version (`WhatsNewRules`) and with the hidden Ctrl+Alt+Shift+N. Help > About Separatron: the icon, the
//! version and the Buy Me a Coffee link, which What's New shows on top too. Port of the Mac app's
//! `HelpView.swift`.

use crate::dialogs::buttons;
use crate::i18n::t;
use crate::menu::MenuId;
use crate::style::{self, size, space};
use crate::{App, Message};
use iced::widget::text::Span;
use iced::widget::{Column, button, column, container, image, rich_text, row, rule, scrollable, span, svg, text};
use iced::{Alignment, Element, Font, Length};

const ENGLISH: &str = include_str!("../help/en.md");
const FRENCH: &str = include_str!("../help/fr.md");
const WHATS_NEW_ENGLISH: &str = include_str!("../whats_new/en.md");
const WHATS_NEW_FRENCH: &str = include_str!("../whats_new/fr.md");
/// Where people buy the developer a coffee.
pub const COFFEE_PAGE: &str = "https://buymeacoffee.com/tleveque23";
/// Buy Me a Coffee's cup.
const COFFEE_ICON: &[u8] = include_bytes!("../icon/buy_me_a_coffee.svg");
const APP_ICON: &[u8] = include_bytes!("../icon/separatron-256.png");
/// FretBinder, the same developer's app, shown on a Mac only.
const FRETBINDER_PAGE: &str = "https://apps.apple.com/app/fretbinder/id6800051428";
const FRETBINDER_ICON: &[u8] = include_bytes!("../icon/fretbinder.png");

/// The help's two pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpPage {
    Guide,
    Shortcuts,
    WhatsNew,
    About,
}

/// A piece of the help text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpBlock {
    Title(String),
    Heading(String),
    Bullet(String),
    Paragraph(String),
}

/// The help's lines, in the app's language: `# ` the title, `## ` a section, `- ` an item.
pub fn blocks(french: bool) -> Vec<HelpBlock> {
    parse(if french { FRENCH } else { ENGLISH })
}

/// What's New, in the app's language, with this version.
pub fn whats_new_blocks(french: bool) -> Vec<HelpBlock> {
    parse(&(if french { WHATS_NEW_FRENCH } else { WHATS_NEW_ENGLISH }).replace("{version}", env!("CARGO_PKG_VERSION")))
}

/// Renders a markdown string (headings, bullets, bold, links) using the same layout as What's New.
pub(crate) fn markdown_view<'a>(source: &str) -> Element<'a, Message> {
    text_page(parse(source))
}

fn parse(source: &str) -> Vec<HelpBlock> {
    source
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            if let Some(rest) = line.strip_prefix("## ") {
                HelpBlock::Heading(rest.to_owned())
            } else if let Some(rest) = line.strip_prefix("# ") {
                HelpBlock::Title(rest.to_owned())
            } else if let Some(rest) = line.strip_prefix("- ") {
                HelpBlock::Bullet(rest.to_owned())
            } else {
                HelpBlock::Paragraph(line.to_owned())
            }
        })
        .collect()
}

/// A run of a line: its text, bold or not, and the page it links to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub link: Option<String>,
}

/// The runs of a line: `**bold**` and `[text](link)`.
pub fn runs(line: &str) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut rest = line;
    let mut bold = false;
    let push = |out: &mut Vec<Run>, text: &str, bold: bool, link: Option<String>| {
        if text.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if last.bold == bold && last.link.is_none() && link.is_none() => last.text.push_str(text),
            _ => out.push(Run { text: text.to_owned(), bold, link }),
        }
    };
    while !rest.is_empty() {
        let star = rest.find("**");
        let bracket = rest.find('[');
        match (star, bracket) {
            (Some(at), other) if other.is_none_or(|other| at < other) => {
                push(&mut out, &rest[..at], bold, None);
                bold = !bold;
                rest = &rest[at + 2..];
            }
            (_, Some(at)) => {
                let close = rest[at..].find("](").map(|close| at + close);
                let end = close.and_then(|close| rest[close..].find(')').map(|end| close + end));
                match (close, end) {
                    (Some(close), Some(end)) => {
                        push(&mut out, &rest[..at], bold, None);
                        push(&mut out, &rest[at + 1..close], bold, Some(rest[close + 2..end].to_owned()));
                        rest = &rest[end + 1..];
                    }
                    _ => {
                        push(&mut out, &rest[..=at], bold, None);
                        rest = &rest[at + 1..];
                    }
                }
            }
            _ => {
                push(&mut out, rest, bold, None);
                rest = "";
            }
        }
    }
    out
}

fn line<'a>(source: &str, font_size: f32) -> Element<'a, Message> {
    let spans: Vec<Span<'a, String>> = runs(source)
        .into_iter()
        .map(|run| {
            let font = if run.bold { bold() } else { crate::style::FONT };
            let underline = run.link.is_some();
            span(run.text).font(font).link_maybe(run.link).underline(underline)
        })
        .collect();
    rich_text(spans).size(font_size).on_link_click(Message::OpenLink).into()
}

impl App {
    pub(crate) fn help_sheet(&self, page: HelpPage) -> Element<'_, Message> {
        if page == HelpPage::About {
            return about_sheet();
        }
        if page == HelpPage::WhatsNew {
            let content = column![
                container(
                    column![
                        row![
                            text(t("Enjoying Separatron? Buy the developer a coffee."))
                                .size(size::CALLOUT)
                                .width(Length::Fill),
                            coffee_button(),
                        ]
                        .spacing(space::MD)
                        .align_y(Alignment::Center)
                    ]
                    .push(fretbinder_link())
                    .spacing(space::MD)
                )
                .padding([space::MD, space::XL]),
                rule::horizontal(1),
                scrollable(
                    container(text_page(whats_new_blocks(crate::i18n::is_french()))).padding([space::LG, space::XL])
                )
                .spacing(space::XS)
                .height(Length::Fill),
                rule::horizontal(1),
                container(buttons(None, (t("Continue"), Some(Message::CloseDialog)))).padding(space::LG),
            ];
            return container(content).width(600).height(560).style(style::dialog).into();
        }
        let tab = |label: &'static str, this: HelpPage| {
            button(text(label).size(size::CALLOUT))
                .style(style::segment(page == this, this == HelpPage::Guide, this == HelpPage::Shortcuts))
                .on_press(Message::OpenHelp(this))
        };
        let tabs = row![tab(t("Separatron Help"), HelpPage::Guide), tab(t("Keyboard Shortcuts"), HelpPage::Shortcuts)];
        let body = match page {
            HelpPage::Guide => text_page(blocks(crate::i18n::is_french())),
            HelpPage::Shortcuts | HelpPage::WhatsNew | HelpPage::About => self.shortcuts_table(),
        };
        let content = column![
            container(tabs).padding(space::LG).center_x(Length::Fill),
            rule::horizontal(1),
            scrollable(container(body).padding([space::LG, space::XL]))
                .style(style::scrollbar)
                .spacing(space::XS)
                .height(Length::Fill),
            rule::horizontal(1),
            container(buttons(None, (t("Done"), Some(Message::CloseDialog)))).padding(space::LG),
        ];
        container(content).width(720).height(680).style(style::dialog).into()
    }

    /// Every menu's shortcuts, as the menus show them.
    fn shortcuts_table(&self) -> Element<'_, Message> {
        let mut list = Column::new().spacing(space::XS);
        for menu in MenuId::ALL {
            let items = self.shortcuts(menu);
            if items.is_empty() {
                continue;
            }
            list = list.push(container(text(menu.title()).size(size::HEADLINE).font(bold())).padding(
                iced::Padding::default().top(if menu == MenuId::File { 0.0 } else { space::LG }).bottom(space::XS),
            ));
            for (label, keys) in items {
                list = list.push(
                    row![
                        text(label).size(size::CALLOUT).width(Length::Fill),
                        text(keys).size(size::CALLOUT).font(bold()).style(style::secondary_text),
                    ]
                    .align_y(Alignment::Center),
                );
                list = list.push(rule::horizontal(1));
            }
        }
        list.into()
    }
}

/// Buy Me a Coffee: its cup and its name, opens the page.
pub(crate) fn coffee_button<'a>() -> Element<'a, Message> {
    button(
        row![
            svg(svg::Handle::from_memory(COFFEE_ICON)).width(18).height(18),
            text(t("Buy Me a Coffee")).size(size::CALLOUT).font(bold())
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
    )
    .padding([space::XS + 2.0, space::MD])
    .style(style::coffee)
    .on_press(Message::OpenLink(COFFEE_PAGE.to_owned()))
    .into()
}

/// The app's license and those of what it includes.
const NOTICES_PAGE: &str = "https://github.com/tleveque23/separatronRust/blob/main/THIRD-PARTY-NOTICES.md";

/// Help > About Separatron.
fn about_sheet<'a>() -> Element<'a, Message> {
    let content = column![
        image(image::Handle::from_bytes(APP_ICON)).width(96).height(96),
        text("Separatron").size(24).font(bold()),
        text(crate::tr!("Version {version}", version = env!("CARGO_PKG_VERSION")))
            .size(size::CALLOUT)
            .style(style::secondary_text),
        rich_text(vec![span(t("MIT license and third-party notices")).link(NOTICES_PAGE.to_owned()).underline(true)])
            .size(size::CALLOUT)
            .on_link_click(Message::OpenLink),
        text(t("Separates a song into its tracks, and finds its chords, lyrics, and tempo, so you can play along."))
            .size(size::CALLOUT)
            .align_x(Alignment::Center),
        container(
            text(t("Enjoying Separatron? Buy the developer a coffee.")).size(size::CALLOUT).align_x(Alignment::Center)
        )
        .padding(iced::Padding::default().top(space::SM)),
        coffee_button(),
    ]
    .push(fretbinder_link().map(|link| {
        column![rule::horizontal(1), link].spacing(space::LG).padding(iced::Padding::default().top(space::MD))
    }))
    .spacing(space::SM)
    .align_x(Alignment::Center);
    let content = column![
        container(content).padding([space::XL, space::XL]).center_x(Length::Fill),
        rule::horizontal(1),
        container(buttons(None, (t("Done"), Some(Message::CloseDialog)))).padding(space::LG),
    ];
    container(content).width(420).style(style::dialog).into()
}

/// FretBinder, the same developer's app for guitarists, on the Mac App Store: on a Mac only.
fn fretbinder_link<'a>() -> Option<Element<'a, Message>> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let sentence = text(t("Try FretBinder, another app by the same developer: the ideal companion for guitarists."))
        .size(size::CALLOUT);
    let link: Vec<Span<'a, String>> =
        vec![span(t("See FretBinder in the App Store")).link(FRETBINDER_PAGE.to_owned()).underline(true)];
    let link = rich_text(link).size(size::CALLOUT).on_link_click(Message::OpenLink);
    Some(
        row![
            image(image::Handle::from_bytes(FRETBINDER_ICON)).width(48).height(48),
            column![sentence, link].spacing(space::XS).width(Length::Fill),
        ]
        .spacing(space::MD)
        .into(),
    )
}

fn text_page<'a>(blocks: Vec<HelpBlock>) -> Element<'a, Message> {
    blocks
        .into_iter()
        .fold(Column::new().spacing(space::SM).max_width(640), |list, block| match block {
            HelpBlock::Title(title) => list.push(text(title).size(24).font(bold())),
            HelpBlock::Heading(heading) => list.push(
                container(text(heading).size(size::HEADLINE + 2.0).font(bold()))
                    .padding(iced::Padding::default().top(space::LG)),
            ),
            HelpBlock::Bullet(item) => {
                list.push(row![text("•").width(16), line(&item, 14.0)].spacing(space::XS).align_y(Alignment::Start))
            }
            HelpBlock::Paragraph(paragraph) => list.push(line(&paragraph, 14.0)),
        })
        .into()
}

fn bold() -> Font {
    style::bold()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_reads_its_titles_items_and_links() {
        for french in [false, true] {
            let blocks = blocks(french);
            assert!(matches!(blocks[0], HelpBlock::Title(_)));
            assert!(blocks.iter().filter(|block| matches!(block, HelpBlock::Heading(_))).count() >= 8);
            let fretbinder = blocks.iter().any(|block| match block {
                HelpBlock::Bullet(item) => runs(item).iter().any(|run| {
                    run.link.as_deref() == Some("https://apps.apple.com/ca/app/fretbinder/id6800051428?l=fr-CA")
                }),
                _ => false,
            });
            assert!(fretbinder, "FretBinder's link, french: {french}");
        }
        // As many sections in both languages.
        let count = |french| blocks(french).iter().filter(|block| matches!(block, HelpBlock::Heading(_))).count();
        assert_eq!(count(false), count(true));
    }

    #[test]
    fn runs_are_bold_or_links() {
        assert_eq!(
            runs("A **bold** word and [a link](https://x.y) end"),
            vec![
                Run { text: "A ".into(), bold: false, link: None },
                Run { text: "bold".into(), bold: true, link: None },
                Run { text: " word and ".into(), bold: false, link: None },
                Run { text: "a link".into(), bold: false, link: Some("https://x.y".into()) },
                Run { text: " end".into(), bold: false, link: None },
            ]
        );
        assert_eq!(runs("[no link"), vec![Run { text: "[no link".into(), bold: false, link: None }]);
    }
}
