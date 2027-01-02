# ADR-0479: A rehearsal that only records

- **Status:** Proposed
- **Date:** 2027-01-02
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0477 (the Live tab), ADR-0027 (Record).
- **Code:** `crates/ui/src/views/live_day/rehearsal.rs`.
- **Tests:** `crates/ui/src/views/live_day/tests.rs`.
- **Supersedes / superseded by:** none.

## Context

A crew tries a show before it goes on air. With Go Live beside the controls, the
trial itself can reach the public.

## Decision

1. **Rehearse, in the Live tab, starts a recording** of the program with the same
   picture and sound as a show. The break works as in a show.
2. **REHEARSAL is written in large letters**, and the button that goes live is
   not on the page until the rehearsal ends.
3. **The truth comes first**: a stream started elsewhere, by a rule or from
   Production, shows as on the air.
4. **A recording that runs already is not a rehearsal.** It goes on, and the page
   says why.

## Options considered

- **Locking Go Live everywhere during a rehearsal.** Left for later: a scheduled
  show would then not go out because of a rehearsal somebody forgot.
- **A private stream.** Rejected: it needs a channel, and can be seen.

## Consequences

- The file is an ordinary recording, with no mark that it is a rehearsal.
- Production does not say that the recording is a rehearsal.
