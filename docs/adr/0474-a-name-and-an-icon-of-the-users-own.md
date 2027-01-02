# ADR-0474: A name and an icon of the user's own

- **Status:** Proposed
- **Date:** 2027-01-01
- **Authors:** mikrotikpb-afk, with the help of an AI assistant
- **Related:** ADR-0035 (the icon in the program), ADR-0219 (safe mode),
  ADR-0391 (notification area).
- **Code:** `apps/desktop/src/brand.rs`, `crates/platform/src/app_icon.rs` and
  its folder, `crates/ui/src/brand.rs`.
- **Tests:** beside each of them.
- **Supersedes / superseded by:** none.

## Context

A studio that runs Open Record on its own computers wants its name and its icon
on the window and in the taskbar. Building a copy with them would put its marks
in a source tree, and each update would need another build.

## Decision

1. **Three optional files**, in the folder `brand` of the settings folder:
   `name.txt` (its first line, 40 characters at most), `logo.png` and
   `icon.ico`. What is missing stays that of Open Record. They are read once, as
   the app starts; a file that cannot be used is logged and ignored.
2. **The name and the logo** show in the title bar, and the name is the title of
   the main window.
3. **The icon**, on Windows, goes to the class of the interface's windows, so
   the main window, the panels and the projectors all have it in the taskbar, and
   to the notification area and the clip notice. Elsewhere the system takes the
   icon from outside the program, and nothing is done.
4. **The About page, the licences, the installer and the file of the program do
   not change**: they say what the program is and who made it.

## Options considered

- **The icon and the name chosen at build time.** Rejected: a build for each
  studio, and its marks in the source.
- **A page in Settings.** Not now: it is set once for a computer, and files can
  be copied to the next one.

## Consequences

- Icons drawn from the file of the program, such as in Explorer, stay those of
  Open Record. A shortcut can have its own.
- The settings archive does not carry these files.
