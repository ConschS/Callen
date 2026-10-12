# Callen

A keyboard-driven terminal calendar with user-owned Markdown files. Built with
Rust and Ratatui. This is the first working prototype of [the vision](docs/vision.md).

## Try it

Use a current stable Rust toolchain (Rust 1.88 or newer):

```sh
cargo run --locked -- --demo
```

The demo has sample events, overlaps, and tasks. Its files live in a temporary
directory and are discarded on exit. Press `?` for help, `ZZ` to save and exit,
or `ZQ` / `QQ` to exit without saving.

For your own calendar:

```sh
cargo run --locked -- --data-dir ./data
```

Without flags, files live in `$XDG_DATA_HOME/callen`, or
`~/.local/share/callen` if that variable is unset. To build an optimized binary:

```sh
cargo build --release --locked
./target/release/callen
```

## Choose where your files live

Pass `--data-dir` to use any folder you own, including a folder inside an
Obsidian vault:

```sh
./target/release/callen --data-dir "$HOME/Documents/My Vault/Callen"
```

Callen creates `events/` and `tasks/` inside that folder. Optional settings live
beside them in `config.yaml`. Use a dedicated folder so other vault notes are
kept outside Callen's record directories. Quote paths containing spaces.

The flag selects the folder for that launch; it does not move existing records
or remember the path for future launches. To move an existing calendar, close
Callen, copy its whole data directory to the new location, and launch with
`--data-dir` pointing there. Keep `events/` and `tasks/` together so relative task
links continue to work. A shell alias or launcher can remember the command.

For multiple computers, sync this folder through your vault's existing sync
setup and pass its local path on each computer. Callen itself does not provide
sync. Only changes saved with `:w` or `ZZ` reach disk and can sync. Use one active
Callen session per calendar and let sync finish before switching computers.
Press `r` to load incoming file changes; automatic file watching is not yet
implemented. Conflicting pending edits cause reload/save to fail rather than
overwrite an externally changed record.

## First walkthrough

1. Use `h/j/k/l` or arrows to move between time cells and days.
2. Press `a` to preview a 15-minute block. Use `l` to grow it and `h` to shrink
   it, then `a` or `Enter` to open the details form. Enter a title and press `Enter`
   to add it. `Tab` moves between fields; `Ctrl-U` clears one. The length field
   also accepts `45m`, `1h 30m`, or an end time such as `3:30pm`.
3. Hover over an event and press `Space`. Use `h/l` to stretch its nearby
   boundary. `Space` again or `Escape` keeps the edits and exits stretching.
   `u` reverses one adjustment at a time.
4. Press `t` or `Tab` to switch to tasks, then `a` to add a task with an estimate and
   deadline. On its row, press uppercase `A` to carry it to the calendar.
5. Move to a time, press `a`, size the block with `h/l`, then press `a` or `Enter`
   for the prefilled details and `Enter` to add the linked block. Return to
   tasks with `Tab` to see the reduced unblocked time. Shortening or deleting
   that block makes the time available again.
6. Type `:w` and Enter to write your changes to disk and keep working. `ZZ`
   saves and exits; `ZQ` / `QQ` exits and discards changes since the last save.

## Keys

| Key | Action |
| --- | --- |
| `h j k l` / arrows | Move through cells; `j/k` move through task rows |
| `w` / `b` | Next / previous event in time order, across dates |
| `e` | Last occupied cell of the hovered block; repeat or use from empty space for the next block's end |
| `0` / `$` in calendar | First / last time cell of the day (00:00 / 23:45 on a 15-minute grid), panning as needed |
| `gg` / `G` in tasks | First / last task; Escape cancels a pending first `g` |
| `[` / `]`, Page Up / Down | Previous / next week |
| `T` | Today |
| `g` in calendar | Enter MM-DD (this year) or YYYY-MM-DD; jump to that day |
| `/` | Search titles on the current screen; `Enter` jumps to the first match |
| `n` / `N` | Next / previous search match, wrapping around |
| `t` / `Tab` | Switch calendar / tasks |
| `a` | Size a new event with `h/l`, then `a` or `Enter` for details; add a task in tasks |
| `:` | Command prompt; `:set editor nvim` changes your editor |
| `:w` then Enter | Save all pending changes and keep working |
| `m` | Preview moving the hovered event with `h/j/k/l`; `m` or Enter applies, Escape cancels |
| `Space` | Stretch with `h/l`; Space or Enter finishes; Escape keeps adjustments |
| `q` | Quantize the hovered event to the nearest grid boundaries; `u` undoes |
| `n` without an active search | Cycle events overlapping the current cell |
| `d` | Delete hovered event or task; a recurring event skips only the hovered occurrence |
| `u` | Undo one change during this session |
| `o` | Open hovered event or task in your editor; recurring edits affect the series |
| `A` in tasks | Carry task to calendar |
| `r` | Reload files changed externally |
| `?` | Help; `j/k` scroll |
| `Escape` | Leave interaction; in normal view, clear search and cancel carrying |
| `ZZ` | Save and exit from normal view |
| `ZQ` / `QQ` | Exit without saving from normal view |
| `Ctrl-C` | Exit without saving from any interaction |

Forms append typed characters; Backspace removes the last character. Escape
discards an unfinished form. A cancelled event form leaves the task carried;
press Escape again to cancel carrying.

Date and deadline inputs accept `MM-DD` using the current year, or `YYYY-MM-DD` when
you want to specify the year. For example, `12-25` jumps to this Christmas.

## Configuration

Create `config.yaml` inside your data directory if you want different defaults:

```yaml
start_hour: 7
end_hour: 22
slot_minutes: 15
# timezone: America/Vancouver
# editor: "nvim"
```

The default window is **7am–10pm**. The UI uses 12-hour times, and time inputs
accept forms such as `7am`, `3:30pm`, and `12 AM`. Numeric configuration hours
use the range 0–24; slot sizes are 15 (default), 30, or 60 minutes. Horizontal
movement pans outside the initial range. Narrow terminals show fewer cells.
The minimum terminal size is 44 columns by 20 rows; 100 × 28 or larger is more
comfortable. Configuration is loaded at startup.
The calendar's time zone defaults to the system's IANA zone (or `TZ` when set).
Use `timezone` to choose another display zone. Legacy one-off events retain their
local wall-clock times; recurring events declare their own source zone and are
converted to the calendar's display zone.

The calendar always shows Sunday through Saturday. Each time slot is two terminal
characters wide, with thin strokes at its boundaries; the seven day rows share
the available terminal height.
Width changes adjust the visible time range without widening the cells.
`w` / `b` jump through events in time order, including overlaps and events on
other dates. They stop at the first and last event.
Recurring occurrences participate in the same navigation and overlap cycling.
`[` / `]` shifts the view by a week. `g` selects the requested date
within its Sunday–Saturday week; `/` searches event titles across all dates (or task titles
on the task screen). Searches ignore case; `n` / `N` cycle the matches.

The UI inherits your terminal's background and normal text styling. Hour lines
are brighter than quarter-hour lines. Thin horizontal rules use an independent
underline color so crossings stay continuous without changing the vertical
lines' brightness. Events and the subdued gray cursor fill their entire allotted
cells without padding or gaps. Moving the cursor over an event preserves its title
and neighboring backgrounds. This uses terminal support for colored underlines
(SGR 58).
Event titles wrap across the available lines inside each box and are vertically
centered. Long words split to fit; an ellipsis marks text that exceeds the box's
height. Resizing automatically adjusts wrapping without changing event times.
Gruvbox colours mark event fills and overdue task deadlines.

Event times accept any minute, such as `09:02`–`10:05`, without snapping on save.
Blocks use partial-slot edges at half-character resolution instead of expanding
outward to whole grid slots. Hovering an event whose times are off the grid shows
its exact start and end in the footer. Very short events occupy at least half a
character so they remain visible. Press `q` to snap both ends to the nearest
configured grid boundary (ties go later), keeping a minimum duration of one slot
and staying within the day. Quantization adds one undo entry; `u` restores the
original times. Edits stay in memory until `:w` or `ZZ`.

The task view uses the same grid rules, seven evenly spaced rows, and subdued
selection. Task names occupy 50% of the table width (rounded to terminal columns);
time, unblocked time, and deadline share the other half. Long names are clipped
within their column. On narrow terminals, durations use compact forms such as
`1h30m`, “Unblocked” becomes “Left”, and deadlines use `MM-DD`. The visible rows
follow the selection as you move through longer lists.

The editor is chosen from `config.yaml`, then `$VISUAL`, then `$EDITOR`, then
`nvim`. Commands may contain quoted arguments, such as `code --wait`; use a
blocking editor so Callen can reload the file when it exits. Commands are
launched directly, without shell expansion.

Press `:` to enter a command, then Enter to run it. `:set editor nvim` or
`:set editor=code --wait` updates the editor for the current session; `:w` or
`ZZ` writes it to the data directory's `config.yaml`. Other settings are preserved. Use
`:set editor?` to show the current editor and `:help` to list commands.
Escape cancels the prompt; Ctrl-U clears the input.

Changes to events, tasks, and settings stay in memory until you save. Enter in
a creation form applies the new record to the current session. Type `:w` and
Enter to save without exiting, or type uppercase `Z` twice to save and exit.
Uppercase `Z` then uppercase `Q` exits without writing changes since the last
save; `QQ` is an alias. Single `Z` or `Q` waits for the second key; Escape cancels
the sequence. Exit forms or
stretching with Escape before using these sequences. Ctrl-C exits any interaction
without saving. Undo still works across saves; undo itself becomes a pending
change that needs `:w` or `ZZ` to persist.

The external editor receives a temporary Markdown copy containing the current
buffer, including unsaved changes. Its edits return to the buffer; the real
record is written only by `:w` or `ZZ`. Reload with `r` merges external file
changes while retaining pending edits. If an externally changed file conflicts
with a pending edit, saving fails and keeps Callen open without overwriting it.

## Moving and recurring events

Hover an event and press `m`. Use `h/l` to move its time and `j/k` to move its day;
`[` / `]` moves it by a week. The preview keeps its duration and exact minute
offset. Press `m` again or Enter to apply one undoable change. Escape cancels the
preview and restores the original cursor. `u` undoes an applied move. Moving
keeps the same file, description, colour, and task connection.

In the event creation form, Tab to **Repeat** after Description. Use `daily`,
`weekly`, `weekdays`, `monthly`, `yearly`, `every 2 weeks`, or
`weekly on mon,wed,fri`. **Repeat end** accepts a date such as `2026-12-31`
(inclusive) or `10 times`; leave it blank to repeat indefinitely. The first date
must match the repeat pattern. The timezone field defaults to the calendar zone.
Monthly repeats on the 31st omit months without that date; yearly February 29th
repeats omit non-leap years. Invalid local starts during a daylight-saving gap
are skipped without consuming the recurrence count.

Each series stays in one Markdown file:

```yaml
title: Morning work
date: 2026-10-12
start: '09:00'
end: '10:00'
rrule: FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=12
timezone: America/Vancouver
skips:
  - 2026-10-14
```

`d` skips only the selected occurrence, recording its date in the source zone.
The file and other occurrences remain; `u` restores the occurrence. To change
one occurrence, skip it with `d` and create a separate replacement with `a`.
There are no edited-occurrence overrides.

**Stretching, moving, quantizing, and editing with `o` affect the whole series.**
Moving shifts the first date, times, skip dates, and repeat end together;
weekday rules shift with the new day. Advanced date filters remain in effect,
so a destination must still fit those filters. Edit the rule through `o` when
changing such a pattern. Delete the series file outside Callen and reload to
remove the entire series.

Manual RRULEs support daily, weekly, monthly, and yearly frequencies with date
filters such as `BYDAY`, `BYMONTHDAY`, and `BYSETPOS`. Use `start` and `end` for
the daily time window; subdaily frequencies and `BYHOUR`/`BYMINUTE`/`BYSECOND`
are rejected. RRULE values, skip dates, and zones are validated before saving.
Zoned occurrences that cross midnight in the display zone render on both days.
The series start and end are local clock times; clock transitions can change
their elapsed duration. Ambiguous local times use the first valid instant;
nonexistent end times retain the block's nominal duration.

## Files

Each event is `events/<filename>.md`; each task is `tasks/<filename>.md`.
New event and task filenames come from their title: `Write proposal.md`, then
`Write proposal (2).md` if that name is already taken. Spaces and Unicode are
preserved; unsafe characters become hyphens and very long names are shortened.
The title inside the file retains its original text. Editing a title later
does not rename its file, keeping task links stable.
Existing UUID and hand-named files work too. Only regular `.md` files directly
inside these folders are loaded.

An event:

```markdown
---
title: Write the proposal
date: 2026-09-21
start: '09:00'
end: '10:30'
color: 2
task: ../tasks/proposal.md
---

Outline, examples, and a first draft.
```

Its optional `task` field links to a task file. `color` is a persisted Gruvbox
palette index, randomly assigned at creation; it carries no category meaning.

A task in `tasks/proposal.md`:

```markdown
---
title: Write the proposal
deadline: 2026-09-23
minutes: 240
---

Notes and acceptance criteria can go here.
```

A task can have several event blocks; each event links to at most one task using
its `task: ../tasks/<filename>.md` field. Links use the filename rather than the
title, so changing a title keeps the connection. Carrying ends after adding one
block; select the task and press `A` again to schedule another.

Pressing `o` shows the task's title in the temporary editor copy, for example
`task: Write the proposal`. To attach an existing event or change its task, type
an exact task title in that field. Clear the value or remove the field to unlink.
Callen resolves the title back to a stable file link when you return. Unknown or
ambiguous titles remain pending for correction or undo and cannot be saved.
An unchanged title keeps the original link even when tasks have duplicate titles;
to choose between duplicates, use a specific `../tasks/<filename>.md` link.
Files opened directly outside Callen still use relative file links.

Unblocked time is the estimate minus the durations of all linked events,
including past events, with a floor of zero. It measures allocated time, not
completion. Allocation updates immediately as blocks are added, resized,
deleted, relinked, or undone; use `:w` or `ZZ` to persist those changes.
For a finite recurring series, allocation sums every non-skipped occurrence,
including past ones, using its elapsed duration. A linked series that repeats
indefinitely fully allocates the task. Skips and replacements change that budget
immediately, just like deleting and recreating individual event blocks.
Edit `minutes` to change a task's estimate. Deleting a task preserves
all event files and their links; undo restores the task and its allocation.

Saving validates all pending records and checks for external conflicts before
writing any files. Each write uses a temporary file and atomic replacement.
Descriptions and unknown
metadata are preserved; YAML formatting and header comments may be normalized
on edits. Undo restores the exact previous bytes, including comments. Undo is
in memory and ends when the app exits. External changes are checked before
overwriting a loaded file; use one Callen process per data directory.

Callen reloads after its editor exits, or when you press `r`. Invalid files
produce an error identifying the file. A failed reload keeps the last valid
view; correct the file and reload. Invalid changes made through `o` remain in
the buffer for correction with `o`, or undo with `u` after dismissing the error.
They cannot be saved until corrected, and `ZQ` / `QQ` discards them.

Validate files without opening the TUI:

```sh
cargo run --locked -- --data-dir ./data --check
```

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/terminal_smoke.py
python tests/terminal_recurrence_smoke.py
```

The modules separate domain rules (`model`), file operations and undo
(`storage`), input transitions (`app`), form parsing (`form`), rendering (`ui`),
recurrence expansion (`recurrence`), configuration (`config`), and sample data (`demo`). `main` handles CLI arguments,
terminal lifecycle, and launching the editor. Workflow tests use temporary
directories and Ratatui's test backend.
The Unix PTY smoke check drives the compiled executable through task creation,
allocation, stretching, undo, editor handoff, resizing, search, deletion, restart,
and clean terminal restoration. It uses Python's standard library.

See [the prototype verification](docs/verification.md) for the requirement audit.

See [prototype decisions and limits](docs/prototype.md) before extending the
implementation. Direct overnight event inputs, additional views, redo,
persistent undo, and automatic file watching are not implemented yet.
# Callen
