# ADR-0477: The day of a stream in a few large buttons

- **Status:** Proposed
- **Date:** 2027-01-02
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0072 (Go Live), ADR-0413 (ending asks first), ADR-0475
  (checks), ADR-0021 (audio routing).
- **Code:** `crates/application/src/services/stream_break.rs`,
  `crates/ui/src/views/live_day.rs`.
- **Tests:** in and beside each of them.
- **Supersedes / superseded by:** none.

## Context

Production shows all there is. Whoever runs a show looks for three things:
start, stop, and what to do when something goes wrong in front of the public.
The last one takes a scene and every microphone, one at a time, in a hurry.

## Decision

1. **A tab, Live**, beside Production: check, go live, take a break, end. It
   drives the same services as Production, and either can be used.
2. **A break in one press**: every microphone that is open is cut, then the scene
   named "Be right back" goes on air, in any language of the interface. A second
   press puts back the scenes and opens only the microphones the break cut.
3. **The microphones come first**, and a missing scene does not keep them open:
   the page says that the picture has not changed.
4. **The stream and the recordings go on** during a break, and so does what the
   computer plays: the break scene can have music.
5. **Ending asks first, a break does not.** The second click of a double one is
   left out.
6. **The break comes first on the page, and words come under the buttons.** What
   is said comes and goes, and must not move a button pressed in a hurry.

## Options considered

- **More buttons in the bar of Production.** Rejected: it is full in a narrow
  window.
- **Choosing the scene of the break in Settings.** Left for later: a name needs
  no setting, and goes with the project to another computer.
- **Dropping the last seconds.** That is the Instant Delay's, which must be on
  before.

## Consequences

- If Open Record closes during a break, its microphones are still muted when it
  opens again, as the mixer shows.
- A microphone that is captured as the sound of an application is not cut.
