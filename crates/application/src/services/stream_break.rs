//! A break in the stream, in one press (ADR-0477): the microphones are cut,
//! a scene that says so goes on air, and another press puts everything back.
//!
//! The microphones come first, and a scene that cannot be shown does not
//! keep them open: what was about to be heard matters most. Only those the
//! break cut are opened again. The stream and the recordings go on.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use openrecord_domain::audio_routing::{InputKind, NodeRef};
use openrecord_domain::ids::SceneId;
use openrecord_domain::studio::{CanvasTarget, StudioCanvas};

use super::audio_routing::AudioRoutingService;
use super::studio::StudioService;

/// What a break did, or its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakDone {
    /// Whether every microphone was cut, or opened again.
    pub sound: bool,
    /// Whether the scene of the break went on air, or the one before it.
    pub scene: bool,
}

impl BreakDone {
    const ALL: Self = Self {
        sound: true,
        scene: true,
    };
}

/// What to put back after the break.
#[derive(Debug)]
struct Before {
    /// The scene of each canvas, in the order of [`StudioCanvas::ALL`];
    /// `None` when the break changed no scene.
    scenes: Option<[Option<SceneId>; 2]>,
    /// The scene service's `opened()`: the scenes of another collection
    /// bear the same numbers.
    opened: u64,
    /// The microphones the break cut.
    cut: Vec<NodeRef>,
}

/// Starts and ends the break (see the module).
#[derive(Debug)]
pub struct StreamBreak {
    studio: Arc<StudioService>,
    routing: Option<Arc<AudioRoutingService>>,
    before: Mutex<Option<Before>>,
}

impl StreamBreak {
    /// Breaks in what `studio` and `routing` put on air.
    #[must_use]
    pub fn new(studio: Arc<StudioService>, routing: Option<Arc<AudioRoutingService>>) -> Self {
        Self {
            studio,
            routing,
            before: Mutex::new(None),
        }
    }

    fn before(&self) -> MutexGuard<'_, Option<Before>> {
        self.before.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a break is on. Waits for one that starts or ends.
    #[must_use]
    pub fn is_on(&self) -> bool {
        self.before().is_some()
    }

    /// The scene of the break: the first one that bears one of `names`,
    /// whatever the case.
    #[must_use]
    pub fn scene(&self, names: &[&str]) -> Option<SceneId> {
        let scenes = self.studio.scenes().snapshot();
        let called = |name: &str| {
            let name = name.trim().to_lowercase();
            names.iter().any(|one| one.to_lowercase() == name)
        };
        let found = scenes.scenes().iter().find(|scene| called(&scene.name));
        found.map(|scene| scene.id)
    }

    /// Cut the microphones and put the scene named one of `names` on air.
    /// Blocks on the disk. A break that is on already is left as it is.
    pub fn start(&self, names: &[&str]) -> BreakDone {
        let mut before = self.before();
        if before.is_some() {
            return BreakDone::ALL;
        }
        let (cut, sound) = self.cut();
        let opened = self.studio.scenes().opened();
        let was = StudioCanvas::ALL.map(|canvas| self.studio.now_on_air(canvas).0);
        let scene = self.scene(names);
        let scene = scene.is_some_and(|scene| self.show(CanvasTarget::Both, scene));
        *before = Some(Before {
            scenes: scene.then_some(was),
            opened,
            cut,
        });
        BreakDone { sound, scene }
    }

    /// Put back what the break changed. Blocks on the disk. A scene that is
    /// gone is left out.
    pub fn end(&self) -> BreakDone {
        let mut held = self.before();
        let Some(before) = held.take() else {
            return BreakDone::ALL;
        };
        // The picture first: the microphones open on the right scene.
        let scene = before.scenes.is_none_or(|scenes| {
            before.opened == self.studio.scenes().opened() && self.put_back(scenes)
        });
        let mut sound = true;
        for node in before.cut {
            sound &= self.mute(node, false);
        }
        BreakDone { sound, scene }
    }

    fn put_back(&self, scenes: [Option<SceneId>; 2]) -> bool {
        if let [Some(one), Some(other)] = scenes {
            if one == other {
                return self.show(CanvasTarget::Both, one);
            }
        }
        let mut done = true;
        for (canvas, scene) in StudioCanvas::ALL.into_iter().zip(scenes) {
            if let Some(scene) = scene {
                done &= self.show(CanvasTarget::One(canvas), scene);
            }
        }
        done
    }

    /// Out of studio mode the stage follows when both canvases do, as when
    /// the user picks the scene.
    fn show(&self, target: CanvasTarget, scene: SceneId) -> bool {
        if self.studio.put_on_air(target, scene).is_err() {
            return false;
        }
        let follows = target == CanvasTarget::Both && !self.studio.is_enabled();
        !follows || self.studio.scenes().set_active_by_rule(scene).is_ok()
    }

    /// Cut the microphones that are heard: which, and whether all were.
    fn cut(&self) -> (Vec<NodeRef>, bool) {
        let Some(routing) = &self.routing else {
            return (Vec::new(), false);
        };
        let inputs = routing.document().inputs;
        let heard = inputs.iter().filter(|input| {
            let kind = &input.kind;
            let microphone = matches!(kind, InputKind::DefaultCapture | InputKind::Capture(_));
            microphone && !input.strip.muted
        });
        let (cut, open): (Vec<NodeRef>, Vec<NodeRef>) = heard
            .map(|input| NodeRef::Input(input.id))
            .partition(|node| self.mute(*node, true));
        (cut, open.is_empty())
    }

    /// Mute `node` or let it be heard. One that is gone is heard by nobody.
    fn mute(&self, node: NodeRef, muted: bool) -> bool {
        self.routing.as_ref().is_some_and(|routing| {
            let done = routing.set_strip_by_rule(node, |strip| strip.muted = muted);
            done.is_ok()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::in_memory::InMemoryAudioRoutingRepository;
    use crate::services::audio_routing::tests::MemoryCodec;
    use crate::services::scene::SceneService;

    const NAMES: [&str; 2] = ["Be right back", "Voltamos já"];

    struct Rig {
        scenes: Arc<SceneService>,
        studio: Arc<StudioService>,
        routing: Arc<AudioRoutingService>,
        pause: StreamBreak,
        show: SceneId,
    }

    /// One scene on air, a microphone and what the computer plays.
    fn rig() -> Rig {
        let scenes = Arc::new(SceneService::in_memory());
        let show = scenes.add_scene(Some("Show")).unwrap();
        scenes.set_active(show).unwrap();
        let studio = Arc::new(StudioService::new(Arc::clone(&scenes)));
        let routing = AudioRoutingService::open(
            Arc::new(InMemoryAudioRoutingRepository::default()),
            Arc::new(MemoryCodec::default()),
        );
        let routing = Arc::new(routing.unwrap());
        let _ = routing.add_input("Mic", InputKind::DefaultCapture).unwrap();
        let pause = StreamBreak::new(Arc::clone(&studio), Some(Arc::clone(&routing)));
        Rig {
            scenes,
            studio,
            routing,
            pause,
            show,
        }
    }

    impl Rig {
        /// What the inputs that are muted capture.
        fn muted(&self) -> Vec<InputKind> {
            let inputs = self.routing.document().inputs;
            let muted = inputs.into_iter().filter(|input| input.strip.muted);
            muted.map(|input| input.kind).collect()
        }

        fn on_air(&self) -> [Option<SceneId>; 2] {
            StudioCanvas::ALL.map(|canvas| self.studio.now_on_air(canvas).0)
        }
    }

    const MIC: [InputKind; 1] = [InputKind::DefaultCapture];
    const NONE: [InputKind; 0] = [];

    #[test]
    fn a_break_cuts_the_microphones_and_comes_back() {
        for studio_mode in [false, true] {
            let rig = rig();
            let away = rig.scenes.add_scene(Some("voltamos JÁ")).unwrap();
            rig.scenes.set_active(rig.show).unwrap();
            rig.studio.put_on_air(CanvasTarget::Both, rig.show).unwrap();
            if studio_mode {
                rig.studio.enter();
            }
            assert_eq!(rig.pause.start(&NAMES), BreakDone::ALL);
            assert!(rig.pause.is_on());
            assert_eq!(rig.on_air(), [Some(away); 2], "studio {studio_mode}");
            assert_eq!(rig.muted(), MIC, "what the computer plays goes on");
            // A second press starts nothing over.
            assert_eq!(rig.pause.start(&NAMES), BreakDone::ALL);

            assert_eq!(rig.pause.end(), BreakDone::ALL);
            assert!(!rig.pause.is_on());
            assert_eq!(rig.on_air(), [Some(rig.show); 2], "studio {studio_mode}");
            assert_eq!(rig.muted(), NONE);
        }
    }

    #[test]
    fn without_its_scene_a_break_still_cuts_the_microphones() {
        let rig = rig();
        let done = rig.pause.start(&NAMES);
        assert_eq!((done.sound, done.scene), (true, false));
        assert_eq!(rig.muted(), MIC);
        assert_eq!(rig.on_air(), [Some(rig.show); 2]);
        assert_eq!(rig.pause.end(), BreakDone::ALL);
        assert_eq!(rig.muted(), NONE);
    }

    #[test]
    fn a_microphone_the_user_had_cut_stays_cut() {
        let rig = rig();
        let inputs = rig.routing.document().inputs;
        let mic = |input: &&openrecord_domain::audio_routing::Input| {
            input.kind == InputKind::DefaultCapture
        };
        let node = NodeRef::Input(inputs.iter().find(mic).unwrap().id);
        let routing = &rig.routing;
        let cut = routing.set_strip_by_rule(node, |strip| strip.muted = true);
        assert!(cut.unwrap());
        rig.pause.start(&NAMES);
        rig.pause.end();
        assert_eq!(rig.muted(), MIC);
    }

    #[test]
    fn a_scene_that_is_gone_keeps_no_microphone_cut() {
        let rig = rig();
        rig.scenes.add_scene(Some("Be right back")).unwrap();
        rig.scenes.set_active(rig.show).unwrap();
        rig.studio.put_on_air(CanvasTarget::Both, rig.show).unwrap();
        assert_eq!(rig.pause.start(&NAMES), BreakDone::ALL);
        rig.scenes.remove_scene(rig.show).unwrap();
        let done = rig.pause.end();
        assert_eq!((done.sound, done.scene), (true, false));
        assert_eq!(rig.muted(), NONE);
    }
}
