//! The sounds of another program's scenes, added to the mixer (ADR-0478).
//!
//! What the user set here stays: an input that captures the same thing
//! already takes the settings of the file only while nobody changed it.

use openrecord_domain::audio_routing::{
    validate, EffectChain, Input, MonitorMode, NodeRef, RoutingCommand, RoutingDocument, Strip,
};

use super::inputs::{add_command, input_name, same_capture};
use super::{AudioRoutingError, AudioRoutingService};
use crate::ports::scene_import::ImportedSound;

/// What became of the sounds, by the names the mixer shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoundsBrought {
    /// Added, or set as the file says.
    pub set: Vec<String>,
    /// Left out: the routing could not hold them.
    pub refused: Vec<String>,
}

/// Whether `input` is as it was added.
fn is_untouched(document: &RoutingDocument, input: &Input) -> bool {
    input.strip == Strip::default()
        && (input.trim - Input::UNITY_TRIM).abs() < f32::EPSILON
        && input.sync_offset_ms == 0
        && input.monitor == MonitorMode::Off
        && chain_of(document, NodeRef::Input(input.id)).is_empty()
}

fn chain_of(document: &RoutingDocument, node: NodeRef) -> EffectChain {
    document.effects.get(&node).cloned().unwrap_or_default()
}

/// Bring `sound` to `document`. Gives the commands that did it and the name
/// of its input; `None` when there is nothing to change.
fn bring(
    document: &mut RoutingDocument,
    sound: &ImportedSound,
) -> Option<(Vec<RoutingCommand>, String)> {
    let same = |input: &&Input| same_capture(&input.kind, &sound.kind);
    let there = document.inputs.iter().find(same).cloned();
    let mut commands = Vec::new();
    let input = if let Some(input) = there {
        if !is_untouched(document, &input) {
            return None;
        }
        input
    } else {
        let add = add_command(document, input_name(&sound.name), sound.kind.clone());
        add.apply(document).ok()?;
        commands.push(add);
        document.inputs.last()?.clone()
    };
    let set = Input {
        trim: sound.trim,
        strip: sound.strip,
        sync_offset_ms: sound.sync_offset_ms,
        ..input.clone()
    };
    let mut settings = Vec::new();
    if set != input {
        settings.push(RoutingCommand::UpdateInput(Box::new(set)));
    }
    if !sound.effects.is_empty() {
        settings.push(RoutingCommand::SetEffectChain {
            node: NodeRef::Input(input.id),
            chain: sound.effects.clone(),
        });
    }
    for command in settings {
        command.apply(document).ok()?;
        commands.push(command);
    }
    (!commands.is_empty()).then_some((commands, input.name))
}

impl AudioRoutingService {
    /// Add `sounds` to the mixer, as one undo step. One that is there
    /// already keeps what the user set; one the routing cannot hold is left
    /// out, and the others are added.
    ///
    /// # Errors
    ///
    /// Those of an edit (storage, engine).
    pub fn bring_sounds(
        &self,
        sounds: &[ImportedSound],
    ) -> Result<SoundsBrought, AudioRoutingError> {
        let mut brought = SoundsBrought::default();
        self.edit_with(|draft| {
            let valid = validate(draft).is_ok();
            let mut with = draft.clone();
            let mut commands = Vec::new();
            for sound in sounds {
                let mut next = with.clone();
                let Some((more, name)) = bring(&mut next, sound) else {
                    continue;
                };
                if valid && validate(&next).is_err() {
                    brought.refused.push(name);
                } else {
                    with = next;
                    commands.extend(more);
                    brought.set.push(name);
                }
            }
            (!commands.is_empty()).then_some(RoutingCommand::Batch(commands))
        })?;
        Ok(brought)
    }
}

#[cfg(test)]
mod tests {
    use openrecord_domain::audio_routing::{DeviceRef, Effect, InputKind, LimiterSettings};

    use super::super::tests::rig;
    use super::*;

    fn mixer(name: &str) -> ImportedSound {
        let device = DeviceRef {
            endpoint_id: "mixer".into(),
            name_hint: None,
            stable_id: None,
        };
        let mut sound = ImportedSound::new(name, InputKind::Capture(device));
        sound.strip.gain = 0.5;
        sound.effects = EffectChain::of(&[Effect::Limiter(LimiterSettings::default())]);
        sound
    }

    fn desktop_muted() -> ImportedSound {
        let mut sound = ImportedSound::new("Desktop", InputKind::DefaultLoopback);
        sound.strip.muted = true;
        sound
    }

    #[test]
    fn sounds_come_with_their_settings_in_one_step() {
        let service = rig().service;
        let before = service.document();
        let brought = service
            .bring_sounds(&[mixer("Table"), desktop_muted()])
            .unwrap();
        // The one that was there keeps its name.
        assert_eq!(brought.set, ["Table", "Desktop Audio"]);
        assert_eq!(brought.refused, [""; 0]);
        let document = service.document();
        assert_eq!(document.inputs.len(), before.inputs.len() + 1);
        let table = document.inputs.last().unwrap();
        assert!((table.strip.gain - 0.5).abs() < f32::EPSILON);
        let node = NodeRef::Input(table.id);
        assert_eq!(chain_of(&document, node).slots.len(), 1);
        let master = document.master().unwrap().id;
        let feeds = |from, to| {
            let mut all = document.connections.iter();
            all.any(|c| c.from == from && c.to == to)
        };
        assert!(feeds(node, NodeRef::Bus(master)));
        let desktop = |document: &RoutingDocument| {
            let mut all = document.inputs.iter();
            let found = all.find(|input| input.kind == InputKind::DefaultLoopback);
            found.expect("the sound of the computer").strip.muted
        };
        assert!(desktop(&document), "heard twice otherwise");

        service.undo().unwrap();
        assert_eq!(service.document().inputs, before.inputs);
        assert!(!desktop(&service.document()));
    }

    #[test]
    fn what_the_user_set_stays() {
        let service = rig().service;
        service.bring_sounds(&[mixer("Table")]).unwrap();
        let document = service.document();
        let mut other = mixer("Another name");
        other.strip.gain = 0.0;
        let brought = service.bring_sounds(&[other]).unwrap();
        assert_eq!(brought, SoundsBrought::default());
        assert_eq!(service.document(), document);
    }

    #[test]
    fn a_sound_too_many_leaves_the_others() {
        let service = rig().service;
        let many: Vec<ImportedSound> = (0..200)
            .map(|index| {
                let executable = format!("program-{index}.exe");
                ImportedSound::new(&executable.clone(), InputKind::Application { executable })
            })
            .collect();
        let brought = service.bring_sounds(&many).unwrap();
        assert!(!brought.set.is_empty() && !brought.refused.is_empty());
        assert_eq!(brought.set.len() + brought.refused.len(), many.len());
        assert!(validate(&service.document()).is_ok());
    }
}
