//! The Live tab over a stream in memory: nothing is sent anywhere.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};
use openrecord_application::in_memory::{InMemoryAudioRoutingRepository, UnavailablePresetCodec};
use openrecord_application::ports::recorder::{
    RecordedFile, Recorder, RecorderError, RecorderStatus,
};
use openrecord_application::services::audio_routing::AudioRoutingService;
use openrecord_application::services::studio::StudioService;
use openrecord_domain::audio_routing::InputKind;
use openrecord_domain::ids::DestinationId;
use openrecord_domain::studio::StudioCanvas;

use super::*;
use crate::theme::ThemeSettings;

/// A stream that starts and ends at once.
#[derive(Default)]
struct Stream {
    live: Mutex<bool>,
    asked: Mutex<Vec<&'static str>>,
}

impl Stream {
    fn set(&self, live: bool, asked: &'static str) {
        *self.live.lock().unwrap_or_else(PoisonError::into_inner) = live;
        self.asked.lock().unwrap().push(asked);
    }

    fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().unwrap().clone()
    }
}

impl GoLive for Stream {
    fn status(&self) -> LiveStatus {
        if *self.live.lock().unwrap() {
            LiveStatus::Live { destinations: 1 }
        } else {
            LiveStatus::Ready { problem: None }
        }
    }

    fn start(&self) -> Result<usize, LiveError> {
        self.set(true, "start");
        Ok(1)
    }

    fn stop(&self) -> Result<(), LiveError> {
        self.set(false, "stop");
        Ok(())
    }

    fn retry(&self, _: DestinationId) -> Result<(), LiveError> {
        Ok(())
    }
}

/// A recorder that writes nothing.
#[derive(Default)]
struct Tape(Mutex<bool>);

impl Tape {
    fn runs(&self) -> bool {
        *self.0.lock().unwrap()
    }

    fn set(&self, runs: bool) {
        *self.0.lock().unwrap() = runs;
    }
}

impl Recorder for Tape {
    fn status(&self) -> RecorderStatus {
        if self.runs() {
            RecorderStatus::Recording {
                path: PathBuf::from("Show.mp4"),
                recorded: Duration::ZERO,
                note: None,
                paused: false,
            }
        } else {
            RecorderStatus::Ready {
                setup: String::new(),
                last: None,
                problem: None,
            }
        }
    }

    fn start(&self) -> Result<PathBuf, RecorderError> {
        if self.runs() {
            return Err(RecorderError::Busy);
        }
        self.set(true);
        Ok(PathBuf::from("Show.mp4"))
    }

    fn stop(&self) -> Result<RecordedFile, RecorderError> {
        self.set(false);
        Ok(RecordedFile {
            path: PathBuf::from("Show.mp4"),
            recorded: Duration::ZERO,
            bytes: 0,
            frames: 0,
            dropped: 0,
            complete: true,
        })
    }
}

struct Rig {
    tape: Arc<Tape>,
    view: Entity<LiveDayView>,
    stream: Arc<Stream>,
    studio: Arc<StudioService>,
    routing: Arc<AudioRoutingService>,
    cx: VisualTestContext,
}

fn rig() -> Rig {
    let stream = Arc::new(Stream::default());
    let mut services = UiServices::in_memory();
    services.live = Arc::clone(&stream) as Arc<dyn GoLive>;
    let tape = Arc::new(Tape::default());
    services.recorder = Arc::clone(&tape) as Arc<dyn Recorder>;
    let scenes = Arc::clone(&services.scenes.service);
    let show = scenes.add_scene(Some("Show")).unwrap();
    scenes.set_active(show).unwrap();
    let studio = Arc::new(StudioService::new(scenes));
    services.studio.service = Some(Arc::clone(&studio));
    let routing = AudioRoutingService::open(
        Arc::new(InMemoryAudioRoutingRepository::default()),
        Arc::new(UnavailablePresetCodec),
    );
    let routing = Arc::new(routing.expect("the routing opens"));
    let _ = routing.add_input("Mic", InputKind::DefaultCapture).unwrap();
    services.audio.routing = Some(Arc::clone(&routing));
    let mut app = TestAppContext::single();
    app.set_global(services);
    app.set_global(Appearance {
        settings: ThemeSettings::default(),
    });
    let window = app.open_window(size(px(900.0), px(900.0)), |_, cx| LiveDayView::new(cx));
    let view = window.root(&mut app).expect("the root is the view");
    let cx = VisualTestContext::from_window(window.into(), &app);
    let mut rig = Rig {
        tape,
        view,
        stream,
        studio,
        routing,
        cx,
    };
    rig.frame();
    rig
}

impl Rig {
    fn frame(&mut self) {
        for _ in 0..2 {
            self.cx.run_until_parked();
            self.cx.update(Window::simulate_next_frame);
        }
        self.cx.run_until_parked();
    }

    fn drawn(&mut self, id: &'static str) -> bool {
        self.cx.debug_bounds(id).is_some()
    }

    fn press(&mut self, id: &'static str) {
        let bounds = self.cx.debug_bounds(id);
        let bounds = bounds.unwrap_or_else(|| panic!("{id} is not drawn"));
        self.cx.simulate_click(bounds.center(), Modifiers::none());
        self.frame();
    }

    fn microphone_cut(&self) -> bool {
        let inputs = self.routing.document().inputs;
        let mut inputs = inputs.iter();
        let mic = inputs.find(|input| input.kind == InputKind::DefaultCapture);
        mic.expect("the microphone").strip.muted
    }
}

#[test]
fn the_end_is_asked_about_and_can_be_kept_from() {
    let mut rig = rig();
    rig.press("live-day-start");
    assert_eq!(rig.stream.asked(), ["start"]);
    assert!(!rig.drawn("live-day-start"));

    rig.press("live-day-end");
    assert_eq!(rig.stream.asked(), ["start"], "one press ends nothing");
    rig.press("live-day-keep");
    assert!(rig.drawn("live-day-end"));

    rig.press("live-day-end");
    rig.press("live-day-end-now");
    assert_eq!(rig.stream.asked(), ["start", "stop"]);
    assert!(rig.drawn("live-day-start"));
}

#[test]
fn a_break_without_its_scene_cuts_the_microphones_and_says_so() {
    let mut rig = rig();
    rig.press("live-day-break");
    assert!(rig.microphone_cut());
    assert!(rig.drawn("live-day-said"), "the picture has not changed");
    rig.press("live-day-break");
    assert!(!rig.microphone_cut());
    assert!(!rig.drawn("live-day-said"));
    assert_eq!(rig.stream.asked(), [""; 0], "the stream is left alone");
}

#[test]
fn what_is_said_moves_no_button() {
    let mut rig = rig();
    let pause = rig.cx.debug_bounds("live-day-break");
    let start = rig.cx.debug_bounds("live-day-start").unwrap();
    rig.press("live-day-break");
    assert!(rig.drawn("live-day-said"));
    assert_eq!(rig.cx.debug_bounds("live-day-break"), pause);
    // The note of the break can take a line more or less.
    let now = rig.cx.debug_bounds("live-day-start").unwrap();
    assert!((now.origin.y - start.origin.y).abs() < px(TALL / 2.0));

    rig.press("live-day-start");
    rig.press("live-day-end");
    assert!(rig.drawn("live-day-keep"), "the end is asked about");
    assert_eq!(rig.cx.debug_bounds("live-day-break"), pause);
}

#[test]
fn a_break_shows_its_scene_and_comes_back_to_the_one_before() {
    let mut rig = rig();
    let scenes = Arc::clone(rig.studio.scenes());
    let show = scenes.active();
    let away = scenes.add_scene(Some(say(Key::LiveDayScene))).unwrap();
    scenes.set_active(show.expect("a scene is active")).unwrap();
    let on_air = |rig: &Rig| rig.studio.now_on_air(StudioCanvas::ALL[0]).0;
    rig.press("live-day-break");
    assert_eq!(on_air(&rig), Some(away));
    assert!(rig.microphone_cut());
    assert!(!rig.drawn("live-day-said"));
    rig.press("live-day-break");
    assert_eq!(on_air(&rig), show);
}

#[test]
fn a_rehearsal_is_recorded_and_sends_nothing() {
    let mut rig = rig();
    rig.press("live-day-rehearse");
    assert!(rig.tape.runs());
    assert!(rig.drawn("live-day-rehearsal"), "it says what it is");
    assert!(!rig.drawn("live-day-start"), "nothing here goes live");
    // The break works as in a show.
    rig.press("live-day-break");
    assert!(rig.microphone_cut());
    rig.press("live-day-break");

    rig.press("live-day-rehearsal-end");
    assert!(!rig.tape.runs());
    assert!(rig.drawn("live-day-said"), "the file is named");
    assert!(!rig.drawn("live-day-rehearsal"));
    assert!(rig.drawn("live-day-start"));
    assert_eq!(rig.stream.asked(), [""; 0], "nothing was sent");
}

#[test]
fn a_recording_that_runs_already_is_no_rehearsal() {
    let mut rig = rig();
    rig.tape.set(true);
    rig.press("live-day-rehearse");
    assert!(!rig.drawn("live-day-rehearsal"));
    assert!(rig.drawn("live-day-said"));
    assert!(rig.tape.runs(), "it goes on");
}

#[test]
fn a_rehearsal_gives_way_to_a_stream_and_to_a_recording_that_stops() {
    let mut rig = rig();
    rig.view.update(&mut rig.cx, LiveDayView::shown);
    rig.frame();
    rig.press("live-day-rehearse");
    assert!(rig.drawn("live-day-rehearsal"));
    let next = |rig: &mut Rig| {
        rig.cx.executor().advance_clock(POLL);
        rig.frame();
    };
    rig.stream.set(true, "elsewhere");
    next(&mut rig);
    assert!(!rig.drawn("live-day-rehearsal"), "it is on the air");
    assert!(rig.drawn("live-day-end"));
    rig.stream.set(false, "elsewhere");
    next(&mut rig);
    assert!(rig.drawn("live-day-rehearsal"));
    rig.tape.set(false);
    next(&mut rig);
    assert!(!rig.drawn("live-day-rehearsal"));
    assert!(rig.drawn("live-day-said"));
}

#[test]
fn the_stream_is_followed_while_the_tab_is_shown() {
    let mut rig = rig();
    rig.view.update(&mut rig.cx, LiveDayView::shown);
    rig.frame();
    assert!(rig.drawn("live-day-start"));
    // Started from the Production tab.
    rig.stream.set(true, "elsewhere");
    rig.cx.executor().advance_clock(POLL);
    rig.frame();
    assert!(rig.drawn("live-day-end"));
    rig.view.update(&mut rig.cx, LiveDayView::leave);
    rig.view
        .read_with(&rig.cx, |view, _| assert!(view.follow.is_none()));
}
