# ADR-0476: What goes wrong, told on the phone

- **Status:** Proposed
- **Date:** 2027-01-01
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0247 (system notifications), ADR-0466 (rules), ADR-0475
  (checks before going live), ADR-0179 (a secret beside no channel).
- **Code:** `crates/application/src/ports/phone_notices.rs`,
  `crates/application/src/services/phone_notices.rs`,
  `crates/updates/src/phone_notices.rs`,
  `crates/ui/src/views/settings/phone_notices.rs`.
- **Tests:** beside each of them.
- **Supersedes / superseded by:** none.

## Context

A scheduled show goes live with nobody in front of the computer. A notification
of the system is then seen by nobody: a stream that lost its sound, or a file that
is missing ten minutes before, is learned of too late.

## Decision

1. **A bot of the user's, on Telegram.** It needs no server of ours and no account
   with us: the user makes the bot and gives its token and a chat.
2. **Only what goes wrong**, whether the window is in front or not. The text is the
   one the system's notification has: fixed sentences, no channel, no file.
3. **Nothing is sent before it is set up**, and the one way to save is a test that
   arrived: what is saved is known to work.
4. **The token and the chat are one secret** in the credential store, under an
   identifier no channel gets. Telegram takes the token in the address, so no error
   of the HTTPS client leaves the adapter; the log already leaves out what that
   client says.
5. **A network that is down is tried again** three times over about two and a half
   minutes. At most four notices are on their way at once.

## Options considered

- **E-mail.** Rejected: a password of the mailbox, and a notice read hours later.
- **A server of ours that pushes.** Rejected: it would know who streams and when.

## Consequences

- With the network down for longer, the notice is lost: it is often the fault itself.
- Open Record has to run. A computer that is off tells nothing.
