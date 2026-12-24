//! Tools > Tuner (Ctrl+Shift+T): FretBinder's guitar and ukulele tuner, in a sheet. It listens to the
//! microphone while it is open and follows the string played (`core::TunerEngine`): the needle shows how far
//! it is, and the zone in the middle fills up in green while it is in tune, until it locks with a bell. Port
//! of the Mac app's `TunerModel.swift` and `TunerView.swift`.

use crate::i18n::{is_french, t, t_str};
use crate::level_meter::zone_color;
use crate::settings::OutputChoice;
use crate::style::{self, radius, size, space};
use crate::{App, Dialog, Message, icons};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Program, Stroke, stroke};
use iced::widget::{Space, button, column, container, pick_list, row, slider, text, toggler};
use iced::{Alignment, Color, Element, Length, Point, Rectangle, Renderer, Size, Subscription, Task, Theme, mouse};
use separatron_audio::{Microphone, MicrophoneEvent};
use separatron_core::{
    HeadstockPlace, HeadstockStep, InstrumentTuning, LevelZone, TunerAdvice, TunerEngine, TunerHeadstock,
    TunerInstrument, TunerNeedle, TunerNeedleSpring, TunerReading, TunerString,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// What the tuner keeps between launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TunerSettings {
    /// `InstrumentTuning::id`.
    pub tuning: String,
    pub headstock: TunerHeadstock,
    /// In cents.
    pub tolerance: f64,
    /// In seconds.
    pub lock_delay: f64,
    pub needle: TunerNeedle,
    /// The microphone by name; `None`: the system's.
    pub input: Option<String>,
}

impl Default for TunerSettings {
    fn default() -> Self {
        Self {
            tuning: InstrumentTuning::standard().id.to_owned(),
            headstock: TunerHeadstock::Acoustic,
            tolerance: TunerEngine::DEFAULT_TOLERANCE,
            lock_delay: TunerEngine::DEFAULT_LOCK_DELAY,
            needle: TunerNeedle::Smooth,
            input: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TunerMessage {
    /// Opens the tuner, or closes it when it is open.
    Toggle,
    Tick,
    Tuning(TuningChoice),
    Auto(bool),
    /// A string's button, by its number.
    Choose(usize),
    ToggleSettings,
    Input(OutputChoice),
    Headstock(HeadstockChoice),
    Tolerance(f64),
    LockDelay(f64),
    Needle(TunerNeedle),
    TryAgain,
    OpenPrivacy,
}

/// A tuning in the pick list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TuningChoice(pub &'static InstrumentTuning);

impl std::fmt::Display for TuningChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let InstrumentTuning { name, notes, instrument, .. } = self.0;
        if *instrument == TunerInstrument::Ukulele {
            write!(f, "{} – ", t(TunerHeadstock::Ukulele.display_name()))?;
        }
        f.write_str(&t_str(name))?;
        if notes.is_empty() { Ok(()) } else { write!(f, " ({notes})") }
    }
}

/// A headstock in the pick list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadstockChoice(pub TunerHeadstock);

impl std::fmt::Display for HeadstockChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(t(self.0.display_name()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Microphones {
    #[default]
    Closed,
    Starting,
    Listening,
    /// Open, but it gives nothing at all.
    Mute,
    Refused,
    Failed,
}

/// The tuner while it is open, and its engine.
pub struct Tuner {
    engine: TunerEngine,
    headstock: TunerHeadstock,
    microphone: Option<Microphone>,
    state: Microphones,
    /// The names of the inputs, read when the tuner opens.
    inputs: Vec<String>,
    show_settings: bool,
    /// The engine counts in seconds from here.
    clock: Instant,
}

impl Tuner {
    pub fn new(settings: &TunerSettings) -> Self {
        let mut engine = TunerEngine::default();
        engine.set_tuning(InstrumentTuning::named(&settings.tuning));
        engine.set_tolerance(settings.tolerance);
        engine.set_lock_delay(settings.lock_delay);
        engine.needle = settings.needle;
        // The ukulele's own is never a choice.
        let headstock = Some(settings.headstock).filter(|headstock| TunerHeadstock::GUITARS.contains(headstock));
        Self {
            engine,
            headstock: headstock.unwrap_or_default(),
            microphone: None,
            state: Microphones::Closed,
            inputs: Vec::new(),
            show_settings: false,
            clock: Instant::now(),
        }
    }

    fn open(&mut self, input: Option<String>) {
        self.engine.reset();
        self.state = Microphones::Starting;
        self.microphone = Some(Microphone::open(input));
    }

    /// Closes the microphone.
    pub fn close(&mut self) {
        self.microphone = None;
        self.state = Microphones::Closed;
        self.show_settings = false;
        self.engine.reset();
    }

    pub fn is_open(&self) -> bool {
        self.state != Microphones::Closed
    }

    pub fn subscription(&self) -> Subscription<TunerMessage> {
        if self.microphone.is_some() {
            iced::time::every(Duration::from_millis(33)).map(|_| TunerMessage::Tick)
        } else {
            Subscription::none()
        }
    }

    /// Takes what the microphone heard. True when a string just locked.
    fn listen(&mut self) -> bool {
        let Some(microphone) = &self.microphone else { return false };
        let events: Vec<MicrophoneEvent> = microphone.events().collect();
        let mut locked = false;
        for event in events {
            match event {
                MicrophoneEvent::Listening => self.state = Microphones::Listening,
                MicrophoneEvent::Heard(reading, at) => locked |= self.take(reading, at),
                MicrophoneEvent::Mute => self.state = Microphones::Mute,
                MicrophoneEvent::Refused => self.state = Microphones::Refused,
                MicrophoneEvent::Failed => {
                    self.state = Microphones::Failed;
                    self.engine.reset();
                }
            }
        }
        if matches!(self.state, Microphones::Refused | Microphones::Failed) {
            self.microphone = None;
        }
        locked
    }

    fn take(&mut self, reading: TunerReading, at: Instant) -> bool {
        // Allowed at last.
        if self.state == Microphones::Mute && reading.level > 0.0 {
            self.state = Microphones::Listening;
        }
        self.engine.take(reading, at.saturating_duration_since(self.clock).as_secs_f64())
    }

    /// The headstock drawn: the ukulele has its own.
    fn shown_headstock(&self) -> TunerHeadstock {
        match self.engine.tuning().instrument {
            TunerInstrument::Ukulele => TunerHeadstock::Ukulele,
            TunerInstrument::Guitar => self.headstock,
        }
    }
}

impl App {
    pub(crate) fn handle_tuner(&mut self, message: TunerMessage) -> Task<Message> {
        match message {
            TunerMessage::Toggle => match self.dialog {
                Some(Dialog::Tuner) => self.dialog = None,
                Some(_) => {}
                None => {
                    // The song would be heard by the microphone.
                    self.mixer.pause();
                    self.toolbar_menu = None;
                    self.tuner.inputs = separatron_audio::input_devices();
                    self.tuner.open(self.settings.tuner.input.clone());
                    self.dialog = Some(Dialog::Tuner);
                }
            },
            TunerMessage::Tick => {
                if self.tuner.listen() {
                    separatron_audio::ring_bell(self.settings.output_device.clone(), self.mixer.master_volume());
                }
            }
            TunerMessage::Tuning(choice) => {
                self.tuner.engine.set_tuning(choice.0);
                self.settings.tuner.tuning = choice.0.id.to_owned();
            }
            TunerMessage::Auto(on) => self.tuner.engine.set_auto(on),
            TunerMessage::Choose(number) => {
                let strings = self.tuner.engine.tuning().strings;
                if let Some(string) = strings.iter().find(|string| string.number == number) {
                    self.tuner.engine.choose(*string);
                }
            }
            TunerMessage::ToggleSettings => {
                self.tuner.show_settings = !self.tuner.show_settings;
                if self.tuner.show_settings {
                    self.tuner.inputs = separatron_audio::input_devices();
                }
            }
            TunerMessage::Input(choice) => {
                self.settings.tuner.input = choice.0.clone();
                self.tuner.open(choice.0);
            }
            TunerMessage::Headstock(choice) => {
                self.tuner.headstock = choice.0;
                self.settings.tuner.headstock = choice.0;
            }
            TunerMessage::Tolerance(cents) => {
                self.tuner.engine.set_tolerance(cents);
                self.settings.tuner.tolerance = self.tuner.engine.tolerance();
            }
            TunerMessage::LockDelay(seconds) => {
                self.tuner.engine.set_lock_delay(seconds);
                self.settings.tuner.lock_delay = self.tuner.engine.lock_delay();
            }
            TunerMessage::Needle(needle) => {
                self.tuner.engine.needle = needle;
                self.settings.tuner.needle = needle;
            }
            TunerMessage::TryAgain => self.tuner.open(self.settings.tuner.input.clone()),
            TunerMessage::OpenPrivacy => {
                if let Some(page) = PRIVACY_PAGE {
                    return Task::perform(crate::blocking(move || open::that_detached(page)), |_| Message::Nothing);
                }
            }
        }
        Task::none()
    }

    pub(crate) fn tuner_sheet(&self) -> Element<'_, Message> {
        let done = row![
            Space::new().width(Length::Fill),
            button(text(t("Done"))).style(style::primary_button).on_press(Message::CloseDialog)
        ];
        container(column![self.tuner.view(&self.settings.tuner).map(Message::Tuner), done].spacing(space::MD))
            .padding(space::XL)
            .width(WIDTH)
            .max_height(MAX_HEIGHT)
            .style(style::dialog)
            .into()
    }
}

const WIDTH: f32 = 520.0;
const MAX_HEIGHT: f32 = 760.0;

/// Where the system lets an app use the microphone.
const PRIVACY_PAGE: Option<&str> = if cfg!(target_os = "macos") {
    Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
} else if cfg!(windows) {
    Some("ms-settings:privacy-microphone")
} else {
    None
};

/// "82.4", or "82,4" in French.
fn decimal(value: f64) -> String {
    let value = format!("{value:.1}");
    if is_french() { value.replace('.', ",") } else { value }
}

fn green(theme: &Theme) -> Color {
    zone_color(LevelZone::Normal, theme.extended_palette().is_dark)
}

/// The needle's color: green in tune, orange close to it, red further.
fn needle_color(engine: &TunerEngine, theme: &Theme) -> Color {
    let dark = theme.extended_palette().is_dark;
    if engine.is_tuned() || engine.is_counting() {
        green(theme)
    } else if engine.cents().abs() < 10.0 {
        if dark { Color::from_rgb8(255, 159, 10) } else { Color::from_rgb8(255, 149, 0) }
    } else {
        zone_color(LevelZone::Over, dark)
    }
}

impl Tuner {
    fn view<'a>(&'a self, settings: &'a TunerSettings) -> Element<'a, TunerMessage> {
        let body: Element<'a, TunerMessage> = if self.show_settings {
            container(self.settings_view(settings)).height(Length::Fill).into()
        } else {
            canvas::Canvas::new(Headstock { tuner: self }).width(Length::Fill).height(Length::Fill).into()
        };
        column![self.bar(), self.readout(), body, self.status()].spacing(space::MD).into()
    }

    /// The tuning, AUTO, and the settings.
    fn bar(&self) -> Element<'_, TunerMessage> {
        let tunings: Vec<TuningChoice> = InstrumentTuning::all().iter().map(TuningChoice).collect();
        row![
            pick_list(tunings, Some(TuningChoice(self.engine.tuning())), TunerMessage::Tuning)
                .style(style::popup)
                .text_shaping(text::Shaping::Advanced)
                .menu_height(360),
            Space::new().width(Length::Fill),
            icons::tip_over(
                toggler(self.engine.is_auto())
                    .label(t("Auto"))
                    .style(style::switch)
                    .size(16)
                    .on_toggle(TunerMessage::Auto),
                t("Finds the string you play. Click a string below to stay on it."),
                icons::TipPosition::Bottom,
            ),
            icons::toggle(icons::SLIDERS, t("Tuner Settings"), self.show_settings, Some(TunerMessage::ToggleSettings)),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center)
        .into()
    }

    /// The string, its frequency, and the gauge.
    fn readout(&self) -> Element<'_, TunerMessage> {
        let engine = &self.engine;
        let string = engine.string();
        let tuned = engine.is_tuned();
        let note = text(string.map_or("–", |string| string.note))
            .size(40)
            .line_height(1.1)
            .font(style::bold())
            .shaping(text::Shaping::Advanced)
            .style(move |theme: &Theme| match string {
                Some(_) if tuned => text::Style { color: Some(green(theme)) },
                Some(_) => text::Style::default(),
                None => style::secondary_text(theme),
            });
        let octave = text(string.map_or_else(String::new, |string| string.octave.to_string()))
            .size(size::HEADLINE)
            .style(style::secondary_text);
        let mut hertz = row![].spacing(space::LG);
        if let Some(string) = string {
            if engine.is_hearing() {
                hertz = hertz.push(
                    text(crate::tr!("Heard: {hertz} Hz", hertz = decimal(engine.frequency())))
                        .style(style::secondary_text),
                );
            }
            hertz = hertz.push(
                text(crate::tr!("Target: {hertz} Hz", hertz = decimal(string.frequency))).style(style::secondary_text),
            );
        } else {
            // Keeps the line's height.
            hertz = hertz.push(text(" "));
        }
        let hearing = engine.is_hearing();
        let cents = text(if hearing {
            let cents = engine.cents().round() as i32;
            if cents > 0 { format!("+{cents}") } else { cents.to_string().replace('-', "−") }
        } else {
            "–".to_owned()
        })
        .size(size::HEADLINE)
        .font(style::semibold())
        .style(move |theme: &Theme| {
            if hearing {
                text::Style { color: Some(needle_color(engine, theme)) }
            } else {
                style::secondary_text(theme)
            }
        });
        column![
            row![note, octave].spacing(2).align_y(Alignment::End),
            hertz,
            canvas::Canvas::new(Gauge { tuner: self }).width(Length::Fill).height(GAUGE_HEIGHT + 18.0),
            cents,
        ]
        .spacing(space::XS)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
    }

    /// What to do, or why the microphone isn't heard.
    fn status(&self) -> Element<'_, TunerMessage> {
        let privacy = PRIVACY_PAGE.map(|_| (t("Open System Settings"), TunerMessage::OpenPrivacy));
        match self.state {
            Microphones::Refused => problem(
                t("Separatron can’t use the microphone. Allow it in the privacy settings of your system."),
                privacy,
            ),
            Microphones::Mute => problem(
                t(
                    "The microphone gives no sound at all. Check that Separatron may use it in the privacy settings of your system, or choose another one in the tuner’s settings.",
                ),
                privacy,
            ),
            Microphones::Failed => problem(
                t(
                    "The microphone didn’t start. Check that one is connected, or choose another in the tuner’s settings.",
                ),
                None,
            ),
            Microphones::Closed | Microphones::Starting | Microphones::Listening => {
                let (words, lit) = match self.engine.advice() {
                    TunerAdvice::Play => (t("Play a string").to_owned(), None),
                    TunerAdvice::Tuned => (format!("✓ {}", t("In tune")), Some(true)),
                    TunerAdvice::Hold => (t("Hold it…").to_owned(), Some(true)),
                    TunerAdvice::Low => (format!("↑ {}", t("Too low: tighten the string")), Some(false)),
                    TunerAdvice::High => (format!("↓ {}", t("Too high: loosen the string")), Some(false)),
                    TunerAdvice::Close => (t("Almost there").to_owned(), Some(false)),
                };
                container(text(words).size(size::HEADLINE - 1.0).style(move |theme: &Theme| match lit {
                    Some(true) => text::Style { color: Some(green(theme)) },
                    Some(false) => text::Style::default(),
                    None => style::secondary_text(theme),
                }))
                .center_x(Length::Fill)
                .into()
            }
        }
    }

    /// The microphone, the headstock, and how the tuner locks.
    fn settings_view<'a>(&'a self, settings: &'a TunerSettings) -> Element<'a, TunerMessage> {
        let mut inputs = vec![OutputChoice(None)];
        inputs.extend(self.inputs.iter().cloned().map(|name| OutputChoice(Some(name))));
        let chosen = OutputChoice(settings.input.clone());
        // Chosen, and unplugged since.
        if !inputs.contains(&chosen) {
            inputs.push(chosen.clone());
        }
        let headstocks = TunerHeadstock::GUITARS.map(HeadstockChoice).to_vec();
        let labeled = |label: &'a str, control: Element<'a, TunerMessage>| {
            row![text(label).width(Length::Fill), control].spacing(space::MD).align_y(Alignment::Center)
        };
        let ranged = |range: (f64, f64), value: f64, step: f64, words: String, message: fn(f64) -> TunerMessage| {
            row![
                slider(range.0..=range.1, value, message).step(step).width(180).style(style::slider),
                text(words).style(style::secondary_text).width(56).align_x(Alignment::End),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center)
        };
        let engine = &self.engine;
        let needles = row(TunerNeedle::ALL.into_iter().enumerate().map(|(index, needle)| {
            button(text(t(needle.display_name())).size(size::CALLOUT))
                .style(style::segment(engine.needle == needle, index == 0, index == 2))
                .padding([space::XS, space::MD])
                .on_press(TunerMessage::Needle(needle))
                .into()
        }));
        let choices = column![
            labeled(
                t("Microphone"),
                pick_list(inputs, Some(chosen), TunerMessage::Input)
                    .style(style::popup)
                    .width(260)
                    .text_shaping(text::Shaping::Advanced)
                    .into()
            ),
            labeled(
                t("Headstock"),
                pick_list(headstocks, Some(HeadstockChoice(self.headstock)), TunerMessage::Headstock)
                    .style(style::popup)
                    .into()
            ),
            labeled(
                t("In tune within"),
                ranged(
                    TunerEngine::TOLERANCES,
                    engine.tolerance(),
                    0.5,
                    format!("±{} ¢", decimal(engine.tolerance())),
                    TunerMessage::Tolerance
                )
                .into()
            ),
            labeled(
                t("Hold before it locks"),
                ranged(
                    TunerEngine::LOCK_DELAYS,
                    engine.lock_delay(),
                    0.1,
                    format!("{} s", decimal(engine.lock_delay())),
                    TunerMessage::LockDelay
                )
                .into()
            ),
            labeled(t("Needle"), needles.into()),
        ]
        .spacing(space::MD);
        column![
            container(choices).padding(space::MD).width(Length::Fill).style(style::group),
            text(t(
                "A cent (¢) is a hundredth of a semitone. The microphone is only on while the tuner is open, and nothing is recorded."
            ))
            .size(size::CAPTION)
            .style(style::secondary_text),
        ]
        .spacing(space::SM)
        .into()
    }
}

fn problem<'a>(words: &'a str, action: Option<(&'a str, TunerMessage)>) -> Element<'a, TunerMessage> {
    let mut buttons = row![].spacing(space::SM);
    for (label, message) in action.into_iter().chain([(t("Try Again"), TunerMessage::TryAgain)]) {
        buttons =
            buttons.push(button(text(label).size(size::CALLOUT)).style(style::secondary_button).on_press(message));
    }
    column![text(words).align_x(Alignment::Center), buttons]
        .spacing(space::SM)
        .align_x(Alignment::Center)
        .width(Length::Fill)
        .into()
}

const GAUGE_HEIGHT: f32 = 48.0;

/// The needle over a scale from -50 to +50 cents. The zone in the middle is what counts as in tune.
struct Gauge<'a> {
    tuner: &'a Tuner,
}

fn label(content: impl Into<String>, position: Point, size: f32, color: Color) -> canvas::Text {
    canvas::Text {
        content: content.into(),
        position,
        size: size.into(),
        color,
        font: style::medium(),
        align_x: iced::alignment::Horizontal::Center.into(),
        shaping: text::Shaping::Advanced,
        ..canvas::Text::default()
    }
}

impl Program<TunerMessage> for Gauge<'_> {
    /// The needle, moved at each frame: no message goes through the app for it.
    type State = TunerNeedleSpring;

    fn update(
        &self,
        spring: &mut TunerNeedleSpring,
        event: &Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<Action<TunerMessage>> {
        let Event::Window(iced::window::Event::RedrawRequested(now)) = event else { return None };
        let engine = &self.tuner.engine;
        let (target, response) = if engine.is_hearing() {
            (engine.cents() / 50.0, engine.needle.response())
        } else {
            // Slowly back to the middle in silence.
            (0.0, 0.8)
        };
        if spring.is_at_rest(target) {
            spring.pause();
            return engine.is_counting().then(Action::request_redraw);
        }
        spring.move_to(target, response, now.saturating_duration_since(self.tuner.clock).as_secs_f64());
        Some(Action::request_redraw())
    }

    fn draw(
        &self,
        spring: &TunerNeedleSpring,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let engine = &self.tuner.engine;
        let ink = theme.palette().text;
        let middle = bounds.width / 2.0;
        let half = middle - space::LG;
        let at = |cents: f32| middle + half * cents / 50.0;
        let line = |x: f32, height: f32, width: f32| {
            Path::rounded_rectangle(
                Point::new(x - width / 2.0, (GAUGE_HEIGHT - height) / 2.0),
                Size::new(width, height),
                (width / 2.0).into(),
            )
        };
        for cents in (-50..=50).step_by(5).filter(|cents| *cents != 0) {
            let height = match cents {
                -50 | 50 => 22.0,
                _ if cents % 10 == 0 => 18.0,
                _ => 10.0,
            };
            frame.fill(&line(at(cents as f32), height, 1.5), ink.scale_alpha(0.28));
        }
        // The zone fills up from below while the note is held in tune.
        let width = 2.0 * half * engine.tolerance() as f32 / 50.0;
        let (top, height) = (2.0, GAUGE_HEIGHT - 4.0);
        let zone = |share: f32| {
            Path::rounded_rectangle(
                Point::new(middle - width / 2.0, top + height * (1.0 - share)),
                Size::new(width, height * share),
                radius::SMALL.into(),
            )
        };
        let green = green(theme);
        frame.fill(&zone(1.0), if engine.is_tuned() { green } else { ink.scale_alpha(0.1) });
        let now = self.tuner.clock.elapsed().as_secs_f64();
        if let Some(share) = engine.countdown(now).filter(|share| *share > 0.0) {
            frame.fill(&zone(share as f32), green);
        }
        if !engine.is_tuned() {
            frame.fill(&line(middle, GAUGE_HEIGHT - 4.0, 2.0), ink.scale_alpha(0.55));
        }
        let needle = if !engine.is_hearing() {
            ink.scale_alpha(0.28)
        } else if engine.is_tuned() {
            Color::WHITE
        } else {
            needle_color(engine, theme)
        };
        frame.fill(&line(middle + half * spring.position() as f32, GAUGE_HEIGHT - 8.0, 4.0), needle);

        for (cents, words) in [(-50, "♭ −50"), (-20, "−20"), (0, "0"), (20, "+20"), (50, "+50 ♯")] {
            // The ends stay inside.
            let (x, align) = match cents {
                -50 => (0.0, iced::alignment::Horizontal::Left),
                50 => (bounds.width, iced::alignment::Horizontal::Right),
                _ => (at(cents as f32), iced::alignment::Horizontal::Center),
            };
            frame.fill_text(canvas::Text {
                align_x: align.into(),
                ..label(words, Point::new(x, GAUGE_HEIGHT + 2.0), size::CAPTION, ink.scale_alpha(0.6))
            });
        }
        vec![frame.into_geometry()]
    }
}

const BUTTON_WIDTH: f32 = 60.0;

/// The headstock, a line for each string, and a button beside each key to choose its string.
struct Headstock<'a> {
    tuner: &'a Tuner,
}

impl Headstock<'_> {
    /// Where the drawing goes in the room given.
    fn frame(&self, room: Size) -> Rectangle {
        let headstock = self.tuner.shown_headstock();
        let height = headstock.height(room.width.into(), room.height.into(), BUTTON_WIDTH.into()) as f32;
        let width = height * headstock.aspect_ratio() as f32;
        Rectangle::new(
            Point::new((room.width - width) / 2.0 + headstock.shift() as f32, (room.height - height) / 2.0),
            Size::new(width, height),
        )
    }

    fn button(&self, string: &TunerString, frame: Rectangle) -> Rectangle {
        let headstock = self.tuner.shown_headstock();
        let middle = place(headstock.button(string.number), frame);
        // The electric guitar's six buttons follow each other: lower in a small window, so none overlap.
        let height = if headstock == TunerHeadstock::Electric { (frame.height * 0.088).min(40.0) } else { 40.0_f32 };
        let size = Size::new(BUTTON_WIDTH, height);
        Rectangle::new(Point::new(middle.x - size.width / 2.0, middle.y - size.height / 2.0), size)
    }

    fn string_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<TunerString> {
        let position = cursor.position_in(bounds)?;
        let frame = self.frame(bounds.size());
        let strings = self.tuner.engine.tuning().strings;
        strings.iter().find(|string| self.button(string, frame).contains(position)).copied()
    }
}

fn place(place: HeadstockPlace, frame: Rectangle) -> Point {
    Point::new(frame.x + frame.width * place.x as f32, frame.y + frame.height * place.y as f32)
}

impl Program<TunerMessage> for Headstock<'_> {
    /// The string under the pointer.
    type State = Option<usize>;

    fn update(
        &self,
        hovered: &mut Option<usize>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<TunerMessage>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let string = self.string_at(bounds, cursor)?;
                Some(Action::publish(TunerMessage::Choose(string.number)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let string = self.string_at(bounds, cursor).map(|string| string.number);
                (std::mem::replace(hovered, string) != string).then(Action::request_redraw)
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        hovered: &Option<usize>,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut canvas = Frame::new(renderer, bounds.size());
        let engine = &self.tuner.engine;
        let headstock = self.tuner.shown_headstock();
        let frame = self.frame(bounds.size());
        let scale = frame.height / headstock.size().1 as f32;
        let at = |place: HeadstockPlace| Point::new(frame.x + place.x as f32 * scale, frame.y + place.y as f32 * scale);
        let ink = theme.palette().text;
        let outline = Path::new(|path| {
            for step in headstock.outline() {
                match step {
                    HeadstockStep::Move(place) => path.move_to(at(place)),
                    HeadstockStep::Line(place) => path.line_to(at(place)),
                    HeadstockStep::Curve(a, b, end) => path.bezier_curve_to(at(a), at(b), at(end)),
                    HeadstockStep::Close => path.close(),
                }
            }
        });
        canvas.fill(&outline, ink.scale_alpha(0.05));
        canvas.stroke(
            &outline,
            Stroke {
                style: stroke::Style::Solid(ink.scale_alpha(0.75)),
                width: (0.5 * scale).max(1.0),
                line_join: canvas::LineJoin::Round,
                ..Stroke::default()
            },
        );
        let current = engine.string();
        let lit = if engine.is_tuned() { green(theme) } else { theme.extended_palette().primary.base.color };
        for string in engine.tuning().strings {
            let active = current.is_some_and(|current| current.is(string));
            let post = place(headstock.post(string.number), frame);
            let nut = place(headstock.nut(string.number), frame);
            let line = Path::new(|path| {
                path.move_to(Point::new(nut.x, frame.y + frame.height));
                path.line_to(nut);
                path.line_to(post);
            });
            let color = if active { lit } else { ink.scale_alpha(0.35) };
            canvas.stroke(&line, Stroke::default().with_color(color).with_width(if active { 3.0 } else { 1.5 }));
            canvas.fill(&Path::circle(post, 3.0), color);
        }
        for string in engine.tuning().strings {
            let active = current.is_some_and(|current| current.is(string));
            let button = self.button(string, frame);
            let line = if active { 2.0 } else { 1.0 };
            let shape = Path::rounded_rectangle(
                Point::new(button.x + line / 2.0, button.y + line / 2.0),
                Size::new(button.width - line, button.height - line),
                radius::MEDIUM.into(),
            );
            canvas.fill(&shape, theme.palette().background);
            if active {
                canvas.fill(&shape, lit.scale_alpha(0.2));
            } else if *hovered == Some(string.number) {
                canvas.fill(&shape, ink.scale_alpha(0.06));
            }
            let border = if active { lit } else { ink.scale_alpha(0.3) };
            canvas.stroke(&shape, Stroke::default().with_color(border).with_width(line));
            let center = button.center();
            canvas.fill_text(canvas::Text {
                font: style::semibold(),
                align_y: iced::alignment::Vertical::Center,
                ..label(string.note, Point::new(center.x, center.y - 7.0), 15.0, ink)
            });
            canvas.fill_text(canvas::Text {
                align_y: iced::alignment::Vertical::Center,
                ..label(
                    format!("{} Hz", decimal(string.frequency)),
                    Point::new(center.x, center.y + 9.0),
                    size::CAPTION - 1.0,
                    ink.scale_alpha(0.6),
                )
            });
        }
        vec![canvas.into_geometry()]
    }

    fn mouse_interaction(&self, _: &Option<usize>, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match self.string_at(bounds, cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Readings about 85 ms apart, the last one now.
    fn play(tuner: &mut Tuner, hertz: f64, readings: u32) {
        let now = Instant::now();
        tuner.clock = now - Duration::from_secs(60);
        for index in (0..readings).rev() {
            tuner.take(TunerReading { level: 0.1, frequency: Some(hertz) }, now - Duration::from_millis(85) * index);
        }
    }

    #[test]
    fn the_settings_are_kept_and_a_bad_one_gives_the_usual() {
        let settings: TunerSettings =
            serde_json::from_str(r#"{"tuning": "ukulele_low_g", "tolerance": 40, "headstock": "electric"}"#).unwrap();
        let tuner = Tuner::new(&settings);
        assert_eq!(tuner.engine.tuning().id, "ukulele_low_g");
        assert_eq!(tuner.engine.tolerance(), 6.0);
        assert_eq!(tuner.shown_headstock(), TunerHeadstock::Ukulele);
        assert_eq!(tuner.engine.lock_delay(), TunerEngine::DEFAULT_LOCK_DELAY);
        let tuner =
            Tuner::new(&TunerSettings { tuning: "?".to_owned(), headstock: TunerHeadstock::Ukulele, ..settings });
        assert_eq!(tuner.engine.tuning(), InstrumentTuning::standard());
        assert_eq!(tuner.shown_headstock(), TunerHeadstock::Acoustic);
    }

    #[test]
    fn a_microphone_allowed_at_last_is_heard() {
        let mut tuner = Tuner::new(&TunerSettings::default());
        tuner.state = Microphones::Mute;
        tuner.take(TunerReading { level: 0.0, frequency: None }, Instant::now());
        assert_eq!(tuner.state, Microphones::Mute);
        play(&mut tuner, 110.0, 3);
        assert_eq!(tuner.state, Microphones::Listening);
        assert_eq!(tuner.engine.string().map(|string| string.note), Some("A"));
        tuner.close();
        assert!(!tuner.is_open() && !tuner.engine.is_hearing());
    }

    #[test]
    fn each_string_has_its_button_in_the_sheet_and_none_overlap() {
        for tuning in [InstrumentTuning::standard(), &InstrumentTuning::ukulele()[0]] {
            for headstock in TunerHeadstock::GUITARS {
                let mut tuner = Tuner::new(&TunerSettings { headstock, ..TunerSettings::default() });
                tuner.engine.set_tuning(tuning);
                let drawing = Headstock { tuner: &tuner };
                for height in [260.0, 400.0] {
                    let room = Rectangle::new(Point::new(20.0, 200.0), Size::new(WIDTH - 2.0 * space::XL, height));
                    let frame = drawing.frame(room.size());
                    for string in tuning.strings {
                        let button = drawing.button(string, frame);
                        assert!(button.x >= 0.0 && button.x + button.width <= room.width, "{headstock:?} {height}");
                        assert!(button.y >= 0.0 && button.y + button.height <= room.height, "{headstock:?} {height}");
                        let click = button.center() + iced::Vector::new(room.x, room.y);
                        let found = drawing.string_at(room, mouse::Cursor::Available(click));
                        assert_eq!(found.map(|found| found.number), Some(string.number));
                        for other in tuning.strings.iter().filter(|other| other.number != string.number) {
                            assert!(button.intersection(&drawing.button(other, frame)).is_none());
                        }
                    }
                }
            }
        }
    }

    /// The tuner in its states, to look at: `SEPARATRON_TUNER_OUT=<folder> cargo test -p separatron-app tuner`.
    #[test]
    fn pictures() {
        let Some(folder) = std::env::var_os("SEPARATRON_TUNER_OUT").map(std::path::PathBuf::from) else { return };
        let french = std::env::var_os("SEPARATRON_TUNER_FRENCH").is_some();
        crate::i18n::set_language(if french { crate::i18n::Language::French } else { crate::i18n::Language::English });
        let shot = |name: &str, dark: bool, tuner: &Tuner, settings: &TunerSettings| {
            let theme = style::theme(dark, None);
            let sheet = container(tuner.view(settings)).padding(space::XL).style(style::dialog);
            let fonts = style::FONT_FACES.iter().copied().chain([icons::FONT_BYTES]);
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings {
                    default_font: style::FONT,
                    default_text_size: style::BODY.into(),
                    fonts: fonts.map(std::borrow::Cow::Borrowed).collect(),
                    ..iced::Settings::default()
                },
                Size::new(WIDTH, 700.0),
                sheet,
            );
            // The needle goes to its place.
            for step in 0..60 {
                let at = Instant::now() + Duration::from_millis(33) * step;
                ui.simulate([iced::Event::Window(iced::window::Event::RedrawRequested(at))]);
            }
            let _ = ui.snapshot(&theme).unwrap().matches_image(folder.join(name)).unwrap();
        };
        let mut settings = TunerSettings::default();
        let mut tuner = Tuner::new(&settings);
        shot("1-silence", false, &tuner, &settings);
        play(&mut tuner, 108.7, 8);
        shot("2-low", false, &tuner, &settings);
        tuner.close();
        tuner.headstock = TunerHeadstock::Electric;
        play(&mut tuner, 196.2, 9);
        shot("3-hold", true, &tuner, &settings);
        tuner.close();
        tuner.headstock = TunerHeadstock::Classical;
        play(&mut tuner, 329.6, 20);
        shot("4-tuned", true, &tuner, &settings);
        tuner.close();
        tuner.engine.set_tuning(InstrumentTuning::named("guitar_half_step_down"));
        tuner.state = Microphones::Mute;
        shot("5-mute", false, &tuner, &settings);
        tuner.close();
        tuner.engine.set_tuning(&InstrumentTuning::ukulele()[0]);
        play(&mut tuner, 445.0, 8);
        shot("6-ukulele", true, &tuner, &settings);
        settings.input = Some("USB Audio".to_owned());
        tuner.show_settings = true;
        shot("7-settings", false, &tuner, &settings);
    }
}
