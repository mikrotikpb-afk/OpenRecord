# ADR-0475: Checks before going live

- **Status:** Proposed
- **Date:** 2027-01-01
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0466 (rules), ADR-0023 (channels), ADR-0109 (meters).
- **Code:** `crates/application/src/services/live_checks.rs`,
  `crates/application/src/ports/live_probe.rs`,
  `crates/platform/src/live_probe.rs`,
  `crates/ui/src/views/automation/draw_ready.rs`.
- **Tests:** beside each of them, and `apps/desktop/src/automation_tests.rs`.
- **Supersedes / superseded by:** none.

## Context

A recorded show can go live with nobody there. A file that was moved, a channel
without its key or a network that is down is then learned of from the viewers.
The same is true of a live show a minute before it starts.

## Decision

1. **One look at what is known**: the channels that are on have their key and
   their server takes a connection, the files of the videos are there, something
   is heard, and the recordings folder has 20 GB free. What cannot be read is said
   to be unknown and spoils nothing.
2. **It starts nothing and sends nothing.** A server is connected to and the
   connection closed: no key, no handshake. Only whether a key is there is read.
   SRT does not take connections, so its server is not asked.
3. **Two ways to it**: a button at the top of Settings > Automation, and a step of
   a rule, **Check before going live**. A scheduled show has it 10 minutes before.
   The step tells the user in a notice that names no channel, as the system can
   show it on the lock screen.
4. **A silence is shown and does not count as wrong**: nobody speaks before a show,
   and a recorded one brings its own sound.

## Options considered

- **Refuse Go Live until all is right.** Rejected: a check can be wrong, and the
  user would be kept from a stream that works.
- **A test stream.** Rejected: most platforms would show it.

## Consequences

- A key that the platform no longer takes is not found: only a stream tells.
- A video in a scene that is not used is looked at too.
