# ADR-0478: The sounds, the vertical scene and the absent camera of an import

- **Status:** Proposed
- **Date:** 2027-01-02
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0425 (scenes of other programs), ADR-0457 (import report),
  ADR-0323 (inputs of the mixer), ADR-0419 (items of the Mobile canvas).
- **Code:** `crates/storage/src/scenes/import/sounds.rs`,
  `crates/storage/src/scenes/import/vertical.rs`,
  `crates/application/src/services/audio_routing/brought.rs`,
  `crates/capture/src/windows/other_programs.rs`.
- **Tests:** in and beside each of them.
- **Supersedes / superseded by:** completes ADR-0425, which left sounds out.

## Context

A studio's scenes were imported with three things to redo by hand. The sound was
left out, with its limiter, and the sound of the computer, muted in the file, was
open here: what the mixing desk sends back would be heard twice. The mixing desk,
turned off at the time of the import, had to be chosen again in each collection.
And a vertical scene that shows a wide one was cut: a scene inside another has
the size of the canvas it is drawn on.

## Decision

1. **A sound of OBS Studio on Windows becomes an input of the mixer**, with its
   volume, balance, delay, mute, gain, limiter, compressor, gate and noise
   suppression. A filter writes only what was changed: the rest is the default
   that the public documentation of OBS Studio gives
   (`obsproject.com/kb`, one page for each filter, read 2027-01-02).
2. **What the public does not hear comes muted**: a sound hidden in every scene,
   for the user alone, behind a push-to-talk key or on no track.
3. **What the user set in the mixer stays.** An input that captures the same thing
   takes the settings of the file only while nobody changed it. All the sounds
   are one undo step, and the message names those set and those refused.
4. **A camera that is not connected is kept**, by the name Windows gives the
   device. It is used once it is connected to the same port. The report says so.
5. **A wide scene on a vertical canvas comes as a group of its items.** When the
   file has one vertical scene, and it shows one wide scene, it becomes the
   vertical layout of that scene: both canvases then follow one choice.

## Options considered

- **A sound for each scene.** Rejected: the mixer is heard whatever the scene, and
  the report says it.
- **Giving the mixer of the file to each collection.** Left for later: the routing
  belongs to the profile.
- **Looking for a camera of the same model on another port.** Rejected: two of one
  model would be mixed up, silently.

## Consequences

- A group is a copy: a source moved in the wide scene does not move in the
  vertical one. A wide scene that holds groups or scenes is not opened.
- A camera that Windows does not list as a video camera has another name when it
  comes back, and has to be chosen.
- How close the noise suppression and the compressor are to the originals was not
  compared by ear.
- Sounds of files of Streamlabs, Linux and macOS are still left out.
