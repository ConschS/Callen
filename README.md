# Callen

Callen connects **what needs to get done** with **the time needed to do it**.
A deadline says when something must be finished; it does not reserve time for
the work. Callen lets you plan that work through multiple calendar blocks
leading up to the deadline.

It is a keyboard-driven terminal application with user-owned Markdown files,
built with Rust and Ratatui. This is the first working prototype of
[the vision](docs/vision.md).

## The planning model

The calendar and task list are two views of the same planning problem:
**what needs doing, by when, and where will the time come from?**

- **Tasks** describe work with a verifiable outcome. Larger undertakings can
  be broken into measurable subtasks, each with its own outcome and time blocks.
- **Deadlines** say when that work must be finished.
- **Estimates** are revisable guesses about how much time the work needs.
- **Linked events** allocate time to that work on the calendar. One task can
  have several blocks across different days.
- **Unblocked time** is the part of an unfinished task's estimate that has not
  yet been allocated to linked events—not a measure of completion.

For example, a proposal due Friday might need four hours: one hour to research
on Monday, two hours to draft on Wednesday, and one hour to revise on Thursday.
That is one task with a deadline and three linked events, not three unrelated
appointments. After scheduling only the first hour, it has three hours unblocked.
After scheduling all four, it is fully allocated, but not necessarily finished.
Completion means the intended outcome has been achieved, not that the estimated
hours have elapsed. The user checks that outcome and records completion separately.

### When a block is not enough

Suppose a proposal has a subtask, **Write the first draft**, estimated at two
hours. Its outcome is checkable: a complete first draft exists. Allocate a
two-hour block to it.

After that block, only the introduction is written. The subtask is not done,
even though all its estimated time was allocated. If you now expect another
hour of work, increase its total estimate from two to three hours. Keeping the
past two-hour block leaves one hour unblocked; allocate a new block to the same
subtask. Repeat as needed until the draft exists, then mark the subtask complete.
The other subtasks retain their own outcomes and budgets.

That extra hour is a new estimate, not a conversion from partial output to
hours of progress. If you spent the full block working but underestimated the
effort, you need not shorten it to represent how much output you produced.
If the block was not used, you can instead shorten or delete it to reflect
what happened and make that allocation available again.

Ordinary appointments can also exist without task links. Callen does not
require every event to represent work toward a deadline. You choose where the
blocks go; it does not automatically schedule them or guarantee a deadline
will be met.

For the product direction, read [the vision](docs/vision.md). For development
and agent guidance, start with [AGENTS.md](AGENTS.md).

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
2. Press `a` to preview a 15-minute block. Use `h` to extend it earlier or `l`
   to extend it later. Reverse direction to shrink back to the initial cell, then
   grow on the other side. Press `a` or `Enter` to open the details form. Enter a title and press `Enter`
   to add it. `Tab` moves between fields; `Ctrl-U` clears one in Insert mode.
   The length field also accepts `45m`, `1h 30m`, or an end time such as `3:30pm`.
   The **Color (0–9)** field lets you choose from the ten palette swatches.
3. Hover over an event and press `Space`. Use `h/l` to stretch its nearby
   boundary. `Space` again or `Escape` keeps the edits and exits stretching.
   `u` reverses one adjustment at a time.
4. Press `t` or `Tab` to switch to tasks, then `a` to add a task with an estimate and
   deadline. On its row, press uppercase `A` to preview its remaining time in week view.
5. The preview already has the task's name and duration. Move it with `h/j/k/l`,
   press Space to switch to resizing with `h/l`, then Enter (or `a`) to place it.
   Use `o` for optional details. Return to tasks with `Tab` to see the reduced
   unblocked time. Shortening or deleting that block makes the time available again.
6. Type `:w` and Enter to write your changes to disk and keep working. `ZZ`
   saves and exits; `ZQ` / `QQ` exits and discards changes since the last save.

## Keys

| Key | Action |
| --- | --- |
| `h j k l` / arrows | Move through cells; `j/k` move through task rows |
| `w` | Next block's start in time order, across dates |
| `b` | Current block's first occupied cell; from there or empty space, previous block's start |
| `e` | Last occupied cell of the hovered block; repeat or use from empty space for the next block's end |
| `0` / `$` in calendar | First / last time cell of the day (00:00 / 23:45 on a 15-minute grid), panning as needed |
| `gg` / `G` in tasks | First / last task; Escape cancels a pending first `g` |
| `h` / `l` in tasks | Collapse / go to parent; toggle group open/closed (`L` also works) |
| `s` in tasks | Add a subtask or subgroup to the hovered group |
| `x` in tasks | Complete or reopen the selected work task |
| `J` / `K` (Shift-J / Shift-K) | Down / up one week, including move previews |
| `M` / `W` (Shift-M / Shift-W) | Month overview / detailed week |
| `o` / `O` / `Enter` in month | Open highlighted day in week view |
| `h/l`, `j/k` in month | Previous/next day, next/previous week |
| `[` / `]`, Page Up / Down | Previous / next week; in month view, previous / next month |
| `T` | Today |
| `g` in calendar | Enter MM-DD (this year) or YYYY-MM-DD; jump to that day, keeping week/month view |
| `/` | Search titles on the current screen; `Enter` jumps to the first match |
| `n` / `N` | Next / previous search match, wrapping around |
| `t` / `Tab` | Switch calendar / tasks |
| `a` | Size a new event with `h/l`, then `a` or `Enter` for details; add a task or group in tasks |
| `:` | Command prompt; `:set editor nvim` changes your editor |
| `:w` then Enter | Save all pending changes and keep working |
| `m` | Preview moving the hovered event with `h/j/k/l`; `m` or Enter applies, Escape cancels |
| `Space` | Stretch with `h/l`; Space or Enter finishes; Escape keeps adjustments |
| `q` | Quantize the hovered event to the nearest grid boundaries; `u` undoes |
| `c` in week view | Cycle events in the current cell, even during search |
| `n` without an active search | Alias for cycling events in the current cell |
| `d` | Delete hovered event or task and its descendants; a recurring event skips only the hovered occurrence |
| `D` in tasks | Delete the task/project and all descendants; one `u` restores the whole subtree |
| `u` | Undo one change during this session |
| `Ctrl-R` | Redo the last undone change |
| `o` | Open hovered event or task in your editor; recurring edits affect the series |
| `A` in tasks | Preview an unfinished work task's remaining time in week; `h/j/k/l` move, Space toggles resizing, Enter places |
| `r` | Reload files changed externally |
| `?` | Help; `j/k` scroll |
| `Escape` | Leave interaction; in normal view, clear search and cancel carrying |
| `ZZ` | Save and exit from normal view |
| `ZQ` / `QQ` | Exit without saving from normal view |
| `Ctrl-C` | Exit without saving from any interaction |

### Vim-style text input

All text fields—event/task details, search, date jumps, and commands—start in
**Insert** mode. Type at the cursor; arrows, Home/End, Backspace, and Delete work
there. `Ctrl-U` clears the field, `Ctrl-W` deletes the previous word, and `Ctrl-K`
deletes to the end. Like Yazi, `Escape` (or `Ctrl-[`) switches to **Normal** mode;
Escape again cancels the prompt. Escape first cancels a pending operator/count
or leaves Visual/Replace mode when applicable. The cursor is a **block** in
Normal/Visual mode, including empty fields, a **beam** in Insert mode, and an
**underline** in Replace mode. Callen restores the terminal's default cursor
shape when leaving text input, handing off to an external editor, or exiting.

In Normal mode:

- `h/l`, `w/b/e`, `W/B/E`, `0/^/$` move by character, word, WORD, or line.
- `f/F/t/T` find a character or stop just before it; `;` repeats the search,
  `,` reverses it. `%` jumps between matching parentheses, brackets, or braces.
  These motions also compose with operators, e.g. `dt,`, `df)`, or `d%`.
- `i/I/a/A` insert; `x/X`, `d/c/y` + motion, `dd/cc/yy`, `D/C`, `s/S`, and `r`
  delete, change, copy, or replace text. Counts work with motions and operators.
- Text objects work with `d/c/y`: `diw`, `ciw`, `yiw`, `daw`, `diW`, `daW`;
  inner/around quotes (`di"`, `ca'`, backticks) and nested bracket pairs
  (`ci(`, `da[`, `yi{`, `di<`). Both opening and closing delimiters work;
  `b` aliases parentheses and `B` braces. Counts compose: `d2aw`, `2di(`.
- `v/V` select text; `iw`, `aw`, quoted and bracketed objects also select in
  Visual mode (`viw`, `vi(`). `d/c/y` act on the selection.
- `p` / `P` paste from the **system clipboard** after / before the cursor;
  in Visual mode they replace the selection. `yy`, `yiw`, and other `y` motions
  copy to the system clipboard, so text can be pasted into other applications.
  Deleting/changing text does not overwrite that clipboard.
- `u` undoes text edits; `Ctrl-R` redoes them, separate from calendar undo.
- `j/k` switch fields, as do `Tab`/`Shift-Tab` in either mode. Field cursors and
  undo histories are retained; copied text can be pasted into another field.

To paste a title copied in another app, open the title field, press `Escape`
to enter Normal mode, then `P` (or `p`). Pasted line breaks and tabs become spaces;
other control characters are removed. A paste is one undoable text edit, never a
form submission. Clipboard errors appear in the form without discarding input.
Native clipboard access supports macOS, Windows, X11, and Wayland compositors
with data-control support; remote/headless sessions may not expose a desktop
clipboard. On Linux, keep Callen open while pasting elsewhere unless a clipboard
manager retains copied text after exit.

`Enter` applies the form from either mode, without saving to disk. A cancelled
event form leaves the task carried; Escape from the calendar cancels carrying.
The external file editor remains configurable through `$VISUAL`, `$EDITOR`, or
`:set editor`; these input bindings do not change that editor's behavior.

Date and deadline inputs accept `MM-DD` using the current year, or `YYYY-MM-DD` when
you want to specify the year. For example, `12-25` jumps to this Christmas.

## Month overview

Press **Shift-M** (`M`) to see the selected date's month. Sunday–Saturday columns
show four to six weeks, including dimmed adjacent-month dates. Today is marked
with `*`. Event titles use their existing colors; `+N` counts entries that do not
fit. Narrow or short terminals may show a date and count instead of titles.
To keep routine classes and work out of this at-a-glance view, events with colors
**0 or 1** are omitted from both titles and counts. This is month-only: they stay
visible in week view, searchable, and fully counted toward task allocation.
Other recurring events remain visible.

Use `h/l` or Left/Right for a day, `j/k` or Up/Down for a week, and `[/]` or
Page Up/Down for a month. Month paging clamps dates such as January 31 to
February 28/29. `J/K` also moves a week. `g` and `T` retain month view.

**o**, **O**, **Enter**, or **Shift-W** (`W`) opens the highlighted day's detailed
week at your remembered time. `a` opens that week and starts event sizing, including when
carrying a task. Month cells select dates, not individual events: use Enter
before deleting, editing, moving, stretching or quantizing an event. Search and
`w/b/e` open the matching event in week view. `Tab` remembers your calendar view
when switching to tasks and back. Escape clears search/carrying without leaving
month view. View shortcuts do not interrupt forms or other interactions.

See [month-view architecture and decisions](docs/month-view.md).

## Configuration

Create `config.yaml` inside your data directory if you want different defaults:

```yaml
start_hour: 7
end_hour: 22
slot_minutes: 15
# editor: "nvim"
show_completed: false
```

The default window is **7am–10pm**. The UI uses 12-hour times, and time inputs
accept forms such as `7am`, `3:30pm`, and `12 AM`. Numeric configuration hours
use the range 0–24; slot sizes are 15 (default), 30, or 60 minutes. Horizontal
movement pans outside the initial range. Narrow terminals show fewer cells.
The minimum terminal size is 44 columns by 20 rows; 100 × 28 or larger is more
comfortable. Configuration is loaded at startup.
All events use the date and clock times written in their files, with no timezone
settings or conversions. Today and the now marker follow the computer's local
clock. **No event, task, or configuration file needs a timezone field.** When
modernizing files, remove obsolete timezone metadata without changing their
written dates or times: do not convert offsets or apply daylight-saving shifts.
Old `timezone` settings are ignored, and legacy event fields remain inert until
removed; Callen does not automatically rewrite existing files.

The detailed week always shows Sunday through Saturday. Each time slot is two
terminal characters wide, with thin strokes at its boundaries. All seven day
rows have exactly the same whole-cell height. Spare terminal rows stay below
the grid rather than making some days and event blocks taller than others.
Width changes adjust the visible time range without widening the cells.
`w` jumps to the next event's start. `b` first goes to the hovered event's first
occupied cell; from there or empty space, it goes to the previous event's start.
They include overlaps and other dates, stopping at the first and last event.
Recurring occurrences participate in the same navigation and overlap cycling.

To make double-booking visible without adding lanes, **time cells containing an
overlap turn white**, across the full height of the day. Titles stay readable in
black, and hovering or cycling does not replace the white fill with cursor gray.
Hover the cell to see **Overlap 1/2**, the
active event's exact times and title; press **`c`** to reveal and target each event
for editing, moving, stretching or deletion. `c` works during search too; `n`
remains next search match while searching. Events merely sharing a time cell
without overlapping show **Cell 1/2** instead, with no conflict marker. Covered
titles reflow into their largest visible fragment rather than leaving chopped
text. Move and placement previews show conflicts before you apply them. The now
marker retains its teal underline where it crosses a conflict. These are visual
warnings, not scheduling restrictions or changes to task allocation.

`J/K` moves down/up a week; `[` / `]` shifts week view backward/forward a week.
In week view, `g` selects the requested date
within its Sunday–Saturday week; `/` searches event titles across all dates (or task titles
on the task screen). Searches ignore case; `n` / `N` cycle the matches.

A small `▾` above the week time axis and a matching muted-teal underline on
today's slot mark **now**, using the computer's local clock. The marker snaps
down to the current 15-minute boundary (9:14 → 9:00; 9:15 → 9:15). With 30/60-minute
cells it marks the containing cell. It appears only when today's date and that
time are visible; it never pans or moves your cursor. The clock refreshes while
idle, including across midnight. Month view keeps its `*` today marker instead.

A muted **`•` at the upper-right edge of the header** means there are unsaved
changes to events, tasks, or settings. It disappears after `:w`, or when undo
restores the saved state. Undo after a save can make it reappear. Unsubmitted
forms and move/placement previews do not count; failed saves and invalid pending
editor edits keep the dot visible. No status bar is added.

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
Event fills use ten warm earth tones, in index order (0–9): `#9D6036`,
`#69503B`, `#B23B2B`, `#A35A49`, `#211A14`, `#A44D22`, `#43382C`,
`#873128`, `#806027`, and `#6B392C`. The first three are orange-brown, tan,
and red. Colors are user-chosen; month view omits 0/1 for routine blocks.
Overdue task deadlines
retain their red warning colour.

Week blocks have faint **vertical color cuts**: the tone varies left-to-right
and stays constant down each column, within six RGB levels of the base color.
One/two-column blocks, month entries, palette swatches, and the gray cursor stay
flat. There is no texture glyph, animation, simulated transparency, added
padding, or text-space loss. Titles inherit the column's tone; partial edges,
labels and placement previews are clipped to the actual grid, including during
resize before the application has refitted its viewport.

For a disposable preview or a release-mode render benchmark (no user data):

```sh
cargo run --release --example visual_check > target/callen-preview.svg
cargo run --release --example visual_check -- --bench
```

Event times accept any minute, such as `09:02`–`10:05`, without snapping on save.
Blocks use partial-slot edges at half-character resolution instead of expanding
outward to whole grid slots. Hovering an event whose times are off the grid shows
its exact start and end in the footer. Very short events occupy at least half a
character so they remain visible. Press `q` to snap both ends to the nearest
configured grid boundary (ties go later), keeping a minimum duration of one slot
and staying within the day. Quantization adds one undo entry; `u` restores the
original times. Edits stay in memory until `:w` or `ZZ`.

The task view is a compact spreadsheet with thin column and row rules and
subdued whole-row selection. It shows as many tasks as fit the terminal height.
Rows have a uniform height of two terminal lines (one on short terminals);
only the leftover line stays below the table instead of stretching rows. Task names occupy 50% of the table width (rounded to terminal columns);
time, unblocked time, and deadline share the other half. Long names are clipped
within their column. On narrow terminals, durations use compact forms such as
`1h30m`, “Unblocked” becomes “Left”, and deadlines use `MM-DD`. The visible rows
follow the selection as you move through longer lists.

Tasks can contain subtasks through **groups**. Press `a`, enter the project title
and deadline, then set the form's Type field to `group`. On that group, press `s`
to create a step with an estimate, or set its Type to `group` for another level.
Leave a child's deadline blank to inherit its parent's deadline. Groups calculate
their Time and Unblocked columns from their steps; schedule individual steps
with `A`. Existing tasks can be placed under a group by editing their `parent`
with `o`, keeping their calendar links intact.

Groups start collapsed. Children appear indented beneath an opened group.
`h` collapses an open group or goes to its parent; `l` (or `L`) toggles a group
open/closed without moving selection. Use `j` to enter its revealed children.
`j/k` and `gg/G` navigate visible rows. Roots and siblings sort by effective
deadline, and searches reveal matches inside collapsed groups. Empty groups
remain visible with zero totals. Expansion is remembered for the session.

Press `x` to finish a step. Completed steps stay in Markdown and in project
estimates, contribute zero unblocked time, and are hidden by default. A group
is complete when all its children are complete; empty groups stay unfinished.
Use `:set show-completed true` to view finished tasks, then `x` to reopen one.
Use `:set show-completed false` to hide them again. This setting follows normal
save and undo behavior. Search includes completed tasks when they are shown.
Completion preserves every event, including future blocks. `d` or `D` deletes
a task or whole project, including nested and hidden completed subtasks. One `u`
restores all deleted records exactly. Linked calendar blocks remain untouched.

The editor is chosen from `config.yaml`, then `$VISUAL`, then `$EDITOR`, then
`nvim`. Commands may contain quoted arguments, such as `code --wait`; use a
blocking editor so Callen can reload the file when it exits. Commands are
launched directly, without shell expansion.

Press `:` to enter a command, then Enter to run it. `:set editor nvim` or
`:set editor=code --wait` updates the editor for the current session; `:w` or
`ZZ` writes it to the data directory's `config.yaml`. Other settings are preserved. Use
`:set editor?` to show the current editor and `:help` to list commands.
Commands use the same Vim-style input: Escape enters Normal mode, Escape again
cancels the prompt; Ctrl-U clears the input in Insert mode.

Changes to events, tasks, and settings stay in memory until you save. Enter in
a creation form applies the new record to the current session. Type `:w` and
Enter to save without exiting, or type uppercase `Z` twice to save and exit.
Uppercase `Z` then uppercase `Q` exits without writing changes since the last
save; `QQ` is an alias. Single `Z` or `Q` waits for the second key; Escape cancels
the sequence. Exit forms or
stretching with Escape before using these sequences. Ctrl-C exits any interaction
without saving. `u` undoes and `Ctrl-R` redoes changes during the session,
including across saves. A new edit clears redo history. Undo and redo only update
the buffer; use `:w` or `ZZ` to persist them.

The external editor receives a temporary Markdown copy containing the current
buffer, including unsaved changes. Its edits return to the buffer; the real
record is written only by `:w` or `ZZ`. Reload with `r` merges external file
changes while retaining pending edits. If an externally changed file conflicts
with a pending edit, saving fails and keeps Callen open without overwriting it.

## Moving and recurring events

Hover an event and press `m`. Use `h/l` to move its time and `j/k` to move its day;
`J/K` or `]` / `[` moves it down/up by a week. The preview keeps its duration and exact minute
offset. Movement stops at the last valid time/date rather than showing an
invalid preview or an error popup. Events must stay within their day.
Press `m` again or Enter to apply
one undoable change. Escape cancels the preview and restores the original cursor
and selected overlapping event. `u` undoes an applied move. Moving
keeps the same file, description, colour, and task connection.

In the event creation form, Tab to **Repeat** after Description. Use `daily`,
`weekly`, `weekdays`, `monthly`, `yearly`, `every 2 weeks`, or
`weekly on mon,wed,fri`. **Repeat end** accepts a date such as `2026-12-31`
(inclusive) or `10 times`; leave it blank to repeat indefinitely. The first date
must match the repeat pattern. Monthly repeats on the 31st omit months without
that date; yearly February 29th repeats omit non-leap years. Recurrences keep
their written clock times on every date; daylight-saving changes do not shift
or skip events.

The Markdown uses the same readable inputs as the form. Each series stays in
one file; you can write `repeat: weekly` directly, without learning RRULE syntax:

```yaml
title: Morning work
date: 2026-10-12
start: '09:00'
end: '10:00'
repeat: weekly on mon,wed,fri
repeat_end: 12 times
skips:
  - 2026-10-14
```

`repeat` accepts the patterns listed above, case-insensitively. `repeat_end`
accepts the same inclusive date or count as the form; omit it to repeat indefinitely.
New events preserve the pattern and end you entered instead of converting them
into an RRULE. Omit `repeat` (or use `none`, `never`, or `once`) for a one-off event.

Existing `rrule: FREQ=WEEKLY` files still work, and `rrule: weekly` works too.
`rrule` is a legacy alias for `repeat`: use only one of them. App edits serialize
that header as `repeat`, retaining its value; simply opening/viewing a file does
not rewrite it. Advanced RRULE expressions remain accepted under either name.

`d` skips only the selected occurrence, recording its original date.
The file and other occurrences remain; `u` restores the occurrence.

**`m`, Space, and `q` change only the hovered occurrence. `o` edits the series.**
Direct edits keep the root date, times, repeat pattern, and repeat end intact,
even when editing the first occurrence. Exceptions live in the same file:

```yaml
overrides:
  2026-10-19:
    date: 2026-10-20
    start: '09:15'
    end: '10:15'
```

The key identifies the original occurrence's date; the nested fields give its
replacement date and clock times. Moving an
exception again retains its original key. An exception can move outside the
repeat pattern or end date without moving other occurrences. Deleting it removes
the exception and adds its original date to `skips`, preventing it from returning.
Undo restores the exact previous contents. Returning an occurrence to its
original schedule removes its exception.

Use `o` to change the series' root schedule, rule, title, or notes. Existing
exceptions keep their specific dates and times; update or remove exceptions
whose original dates would no longer belong to a changed rule. Delete the series
file outside Callen and reload to remove the entire series.

For advanced patterns, manual RRULEs support daily, weekly, monthly, and yearly frequencies with date
filters such as `BYDAY`, `BYMONTHDAY`, and `BYSETPOS`. Use `start` and `end` for
the daily time window; subdaily frequencies and `BYHOUR`/`BYMINUTE`/`BYSECOND`
are rejected. Repeat patterns/endings, exception dates and times, and skip dates are validated
before saving. All durations are calculated from the written start and end
clock times, including on daylight-saving transition dates.

## Short, readable event titles

For people and agents creating calendar entries: aim for **roughly 8–10
characters** in an event title when practical. More than 10 can be hard to read
in the actual calendar, even for a three-hour block. This is a readability
recommendation, not a hard limit; keep enough context to identify the event
rather than forcing an obscure abbreviation. Wrapping does not guarantee that
long titles will be visible.

Use compact labels such as `COMM A3`, `ECON T2`, or `RA mtg`. Put full course
names, locations, explanations, and other details in the Markdown body, not the
title. Keep important uncertainty visible with a short marker: `M100 !3h?`
means the three-hour duration is unconfirmed. Explain in the notes exactly what
is known and what is estimated; do not make confirmed start times sound uncertain
when only the duration or end time is unknown. Avoid long title warnings such as
`duration UNCONFIRMED (~3h)`.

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

Its optional `task` field links to a task file. `color` is a persisted ten-colour
earth-tone palette index. All new events default to color **2 (red)**, which you can replace
in **Color (0–9)**; the chosen index is saved unchanged.

### Color authoring conventions

Use these meanings when creating or modernizing calendar files:

| Color | Meaning | Month overview |
| --- | --- | --- |
| `0` / `1` | Normal recurring classes and work; preserve the existing distinction between these two | Hidden from titles and counts |
| `2` | A novel, exceptional, or non-routine event outside the normal recurring schedule | Visible |
| `3` | Something enjoyable, such as eating; it may be part of the recurring schedule | Visible |

These are authoring conventions, not automatically inferred categories. A color
alone must not create/remove recurrence, alter times, or change task allocation
or completion. Week view and search retain all colors. Other colors have no new
assigned meaning; preserve them unless a reclassification is clear.

Palette shades **3 and 8 have already been swapped**: 3 is now `#A35A49`, and
8 is `#806027`. Do not blindly swap stored indices again when migrating; choose
colors by the meanings above. Older indices wrap into the current palette
without rewriting event files.

For a ready-to-use agent prompt covering colors, readable recurrence, timezone
removal and safe preservation, see [Modernizing Markdown files](docs/markdown-migration.md).

### Task and group files

A task in `tasks/proposal.md`:

```markdown
---
title: Write the proposal
deadline: 2026-09-23
minutes: 240
---

Notes and acceptance criteria can go here.
```

A group in `tasks/Launch Callen.md`:

```markdown
---
title: Launch Callen
kind: group
deadline: 2026-11-01
---

Project notes.
```

A child in `tasks/Write documentation.md`:

```markdown
---
title: Write documentation
parent: ./Launch Callen.md
minutes: 180
---
```

Omitted `kind` means a work task; groups omit `minutes` because their totals are
calculated. Roots need a deadline. Children can inherit it from their nearest
ancestor or set their own fixed deadline. `completed: true` marks a finished
work task. Groups derive completion from their children.

Parent links refer to files in the same `tasks/` folder. The `o` editor copy
shows a readable name such as `parent: Launch Callen`. It also accepts a project
path such as `Launch Callen / Documentation`, or an explicit `./<filename>.md`
link to distinguish duplicate names. Titles and parent relationships can change
without changing filenames or event links. Clear `parent` and supply a deadline
to make a child a root task. Self-links, cycles and work tasks used as parents
are rejected. A missing parent, such as during sync, leaves its children visible
at the root with `!`; an unresolved inherited deadline displays `?`.

A task can have several event blocks; each event links to at most one task using
its `task: ../tasks/<filename>.md` field. Links use the filename rather than the
title, so changing a title keeps the connection. `A` opens a named block preview
for the remaining unblocked time. If fully allocated, it offers the full estimate
for additional work. A block is limited to one day (24 hours); longer budgets need
multiple blocks. Near midnight the preview starts earlier to preserve its length.
Move with `h/j/k/l` or arrows, `J/K` or `[/]` for weeks. Space toggles `h/l`
resizing; Enter or `a` places the linked block directly, and `o` opens optional
details. Escape cancels the preview without changing allocation. Carrying ends
after adding one block; select the task and press `A` again to schedule another.

Pressing `o` shows the task's title in the temporary editor copy, for example
`task: Write the proposal`. To attach an existing event or change its task, type
an exact task title in that field. Clear the value or remove the field to unlink.
Callen resolves the title back to a stable file link when you return. Unknown or
ambiguous titles remain pending for correction or undo and cannot be saved.
An unchanged title keeps the original link even when tasks have duplicate titles;
to choose between duplicates, use a specific `../tasks/<filename>.md` link.
Files opened directly outside Callen still use relative file links.

An unfinished work task's unblocked time is its estimate minus the durations of all linked events,
including past events, with a floor of zero. It measures allocated time, not
completion. Allocation updates immediately as blocks are added, resized,
deleted, relinked, or undone; use `:w` or `ZZ` to persist those changes.
For a finite recurring series, allocation sums every non-skipped occurrence,
including past ones, using its elapsed duration. An exception contributes its
edited duration in place of the original occurrence, so it is counted once.
A linked series that repeats indefinitely fully allocates the task. Skips and
occurrence edits update that budget immediately.
Edit `minutes` to change a task's estimate. Deleting a task preserves
all event files and their links; undo restores the task and its allocation.

A group's estimate sums its descendant work-task estimates, including completed
steps. Its unblocked time sums each unfinished step's unblocked time separately.
Overbooking one step cannot use another step's budget. For example, research
estimated at 2h with 3h booked plus writing estimated at 3h with no blocks gives
a 5h project estimate and 3h unblocked. Groups cannot receive event blocks
directly; use a child such as Planning for general project work. To organize an
existing scheduled task, create a group and set that task's parent. Automatic
splitting and redistribution of existing blocks is not implemented.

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
python tests/terminal_subtasks_smoke.py
python tests/terminal_month_smoke.py
```

The `calendar` module defines calendar views and month date geometry;
`ui::month` renders its read-only overview over the same occurrence cache as week view.
The `clipboard` module provides native clipboard I/O with an injectable test backend.
The modules separate domain rules (`model`), file operations and undo
(`storage`), input transitions (`app`), form parsing (`form`), rendering (`ui`),
recurrence expansion (`recurrence`), configuration (`config`), and sample data (`demo`). `main` handles CLI arguments,
terminal lifecycle, and launching the editor. Workflow tests use temporary
directories and Ratatui's test backend.
The Unix PTY smoke check drives the compiled executable through task creation,
allocation, stretching, undo, editor handoff, resizing, search, deletion, restart,
and clean terminal restoration. It uses Python's standard library.
The `tasks` module derives hierarchy, inherited deadlines and project totals.
The subtasks PTY check covers group/child creation, inherited deadlines,
scheduling, completion, reopening, exact undo, save/discard and restart.

See [the prototype verification](docs/verification.md) for the requirement audit.

See [prototype decisions and limits](docs/prototype.md) before extending the
implementation. Direct overnight event inputs, views beyond week/month,
persistent undo/redo, and automatic file watching are not implemented yet.
# Callen
