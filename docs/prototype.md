# Prototype decisions

These are reversible implementation choices for the first prototype, not
amendments to [the product vision](vision.md).

## Implemented slice

- A primary seven-day view, vertical days, horizontal time. Time slots span two
  terminal characters with thin boundary strokes. Day rows have identical
  whole-cell heights; unused remainder rows stay outside the grid. Events,
  cursor fills, grid rules and title placement use the same quantized geometry.
  It always starts on Sunday. Resizing never adds weeks or widens cells.
- A live now indicator in week view: a small `▾` in the gap above time labels
  and a muted-teal underline beneath today's current cell. Time is floored to
  the current quarter-hour on the computer's local clock; 30/60-minute grids mark
  its containing cell. Off-screen dates/times have no marker. It preserves text,
  fills and cursor position; only two existing underline colors change.
- A muted `•` in the right header margin on week, month and task screens indicates
  pending file differences, including settings and invalid pending editor edits.
  Saving or exact undo to the saved state clears it; undo after saving can restore
  it. Draft input and move/placement previews are not pending file changes.
- Cell navigation through empty space and events, with horizontal panning and
  week navigation. Shift-J/K moves down/up one week, including move previews.
  The default view contains only the calendar.
- Shift-M opens a Sunday-first month overview with four to six rows of weeks,
  event titles and overflow counts. Routine colors 0/1 are excluded from both
  titles and counts; week view, search, allocation and files are unchanged.
  `o` / `O`, Shift-W or Enter opens the selected
  date's detailed week; `a` opens week placement. Month is date selection, not
  event selection, so event editing requires drill-down. See the
  [month-view architecture](month-view.md) for state ownership, keys, geometry,
  recurrence integration and provisional choices.
- Filled earth-tone event blocks with titles, a modest hovered highlight, and a
  cell cursor. All new events default to palette index 2 (red), editable as
  Color (0–9) with all ten swatches visible. The chosen index is persisted;
  colors 0/1 are omitted from month view for routine classes/work. The user's
  authoring convention uses 2 for novel/non-routine events and 3 for enjoyable
  activities such as eating, including recurring ones. These meanings are not
  inferred or enforced by the app. Palette shades 3/8 are already swapped;
  migration must not blindly swap stored indices again.
  Week blocks use vertical cuts in five precomputed tones spanning ±6 RGB levels:
  one tone per column, constant from top to bottom. One/two-column boxes, month
  entries, swatches, and gray previews stay flat. No noise, alpha tricks, borders,
  padding, font changes, or animation. Titles and fractional edges inherit the
  column tone. Writes use checked coordinates; grid capacity follows the actual
  frame, with offscreen cursors/previews omitted during an in-flight resize.
- Titles wrap within each event's available width and height and are vertically
  centered. Long words split as needed; overflowing text ends with an ellipsis.
  Unicode graphemes stay intact, and partial-slot edges retain their fills.
  Authoring guidance for people and agents: prefer roughly 8–10-character event
  titles, not a hard limit. Longer labels can be hard to read even in three-hour
  blocks. Keep recognizable identifiers and compact uncertainty markers such as
  `M100 !3h?`; put full names and precise uncertainty explanations in the notes.
  See [the title guidelines](../README.md#short-readable-event-titles).
- Terminal-default background and text, with brighter hour strokes and dimmer
  quarter-hour strokes. Horizontal day rules use independently colored underlines
  (SGR 58), so both axes keep their brightness at crossings. Events and the cursor
  fill their allotted time spans without padding or reversed colors.
  The cursor preserves event titles and neighboring backgrounds.
  The cursor uses subdued gray. A complete week grid requires at least 20 terminal rows.
- Minute-accurate event times, with partial-slot edges at half-character resolution
  and exact off-grid times shown in the footer while hovered. Rendering never
  changes stored times. `q` snaps the hovered event to the nearest configured
  grid boundaries (ties later, minimum one slot, within the day); `u` undoes it.
  Exact hovered times remain visible alongside search and carrying indications.
  `ZZ` saves and quits, `ZQ` / `QQ` quits without saving, and `:w` saves without quitting.
  Ctrl-C quits any interaction without saving.
- Event creation from the cursor; duration or end-time input; stretching;
  deletion; session undo/redo (`u` / Ctrl-R); preferred-editor integration.
  `m` previews moving an entire event with h/j/k/l (or arrows), including day
  and week changes. `m` or Enter applies one change; Escape cancels and restores
  the cursor. Exact minutes, duration, file identity, metadata and links survive.
  Invalid move steps stay on the last valid preview at day boundaries;
  one-off moves clamp to the last valid minute. Escape restores overlap selection as well as cursor date/time. Off-grid
  moves keep horizontal viewport origins aligned to time cells across pans/resizes.
  Space or Enter finishes stretching; `a` or Enter finishes sizing a new block.
  Stretching beyond midnight or below one minute is a silent no-op rather than
  opening a notice and trapping the user in the interaction.
- Recurring events use one file with `date`, readable `repeat` (for example
  `weekly`), optional `repeat_end` (an inclusive date or `10 times`), and `skips`.
  Files and forms accept the same daily/weekly/weekdays/monthly/yearly patterns,
  intervals and selected weekdays. Creation preserves the user's pattern and end;
  compilation to iCalendar rules is internal only. Legacy `rrule` headers accept
  both existing RRULEs and friendly text; edits serialize the header as `repeat`
  without changing its value. Duplicate `repeat`/`rrule` headers are rejected.
  Occurrences participate in hover, overlap cycling, w/b and title search.
  The first date must fit the rule. Date filters follow iCalendar semantics,
  omitting invalid dates instead of clamping them. All events use floating
  wall-clock times: no conversions, daylight-saving gaps, or midnight splits.
  No event, task or configuration file needs timezone metadata. Legacy event
  `timezone` fields are inert and old config settings are ignored for compatibility;
  a deliberate file modernization can remove them without time conversion.
  See the [Markdown migration prompt](markdown-migration.md).
- `d` on a series adds a skip for only the hovered occurrence; `u` restores it.
  Space, m and q affect only that occurrence, including the first occurrence.
  The root date, times, and repeat rule remain intact. Original-date-keyed
  `overrides` in the same file store replacement date/start/end. Exceptions remain navigable outside the original repeat window;
  overlapping exceptions retain distinct identities. Deleting an exception
  removes it and skips its original date. Returning to the original schedule
  removes the exception. `o` continues editing the series; existing exceptions
  retain their own times and must still refer to valid original occurrences.
- A separate task screen with title, estimate, unblocked time, and deadline.
  It fills the available height with spreadsheet rows, thin rules and modest
  vertical spacing, without an arbitrary task-count cap. Every row is exactly
  two terminal lines (one on short terminals), and selection fills the whole row
  through its bottom rule. Only a leftover line stays below the grid; rows never
  stretch or alternate in height.
  Titles take 50% of the table width; the other fields share the remaining half.
  The list scrolls to keep the selected task visible. `t` or Tab switches screens;
  uppercase `T` goes to today in the calendar. Roots and siblings sort by their
  effective deadline, with indented children kept beneath their parent.
  Groups start collapsed; `l`/`L` toggles them without moving selection.
  `A` opens week view with a named preview for a task's remaining allocation.
  `h/j/k/l` moves it, Space toggles `h/l` sizing, and Enter/`a` places it directly;
  `o` opens optional details. Carrying ends after one linked event.
- Nested groups calculate estimates and unblocked time from descendant work
  tasks. Each step has one parent and an estimate; groups have no direct budget
  or event allocation. Children inherit deadlines unless explicitly set.
  `a` creates a task or group, `s` adds a child, `h/l` navigates the tree,
  `x` completes/reopens a work task. Completed records remain on disk and in
  estimates, contribute zero unblocked time, and are hidden by default.
  `:set show-completed true/false` changes visibility. Search expands ancestors
  of matching visible-status tasks. See [subtasks details](subtasks-plan.md).
- Markdown files with YAML facts, arbitrary Markdown descriptions, and
  editable relative task links. The `o` editor copy shows task titles and accepts
  exact titles for relinking; stable file references remain on disk.

## Provisional interaction choices

- `ui::draw_at` takes one clock snapshot for now/today/deadline rendering; `draw`
  supplies the computer's local wall clock. The main loop
  polls input with a one-second timeout so idle clock changes refresh without
  cursor movement or busy-waiting. This is not automatic file watching.
  `Store::has_unsaved_changes` reads the existing pending-file map, not revision
  counters or undo history; no extra dirty flag can drift out of sync.

- The initial window is 7am–10pm with 15-minute cells. Settings are in
  `config.yaml`. Narrow terminals reduce the visible range; moving off the
  edge pans the window. Days do not grow extra lanes for overlaps.
- Display times and form prefills use 12-hour notation (`7am`, `3:30pm`).
  Inputs accept am/pm; event files retain their unambiguous HH:MM format.
- One complete week needs 20 terminal rows.
  The displayed date range stays put while navigating within it and scrolls
  by weeks when the cursor leaves it. Resizing keeps the cursor visible.
- Date inputs accept `MM-DD` for the current year or `YYYY-MM-DD` for an
  explicit year. `g` opens a centred date box; Enter selects that date within
  its Sunday–Saturday week (or containing month in month view).
  `/` searches titles on the current screen, ignoring case; Enter
  jumps to the first match. `n` / `N` cycle and wrap through the results.
  Escape from the normal view clears the search.
- `w` jumps to the next event's start in chronological order, including overlaps
  and other dates. `b` first jumps to the hovered block's first occupied cell;
  from there or empty space, it jumps to the previous event's start. Navigation
  stops at either end, preserving the hovered occurrence and overlap selection.
- `e` jumps to the hovered block's last occupied cell, keeping that event hovered
  for end stretching. From empty space or its final cell, jump to the next
  block's end. Recurring blocks use the hovered occurrence's written end time.
- In the calendar, `0` / `$` jumps to 00:00 / the last time cell before midnight
  on the same day, panning beyond the configured default time range as needed.
- In tasks, `gg` / `G` jumps to the first / last task and scrolls to keep it
  visible. The first `g` waits for a second; Escape cancels, and another key
  cancels the prefix while performing its normal action. Calendar `g` still
  opens date entry. These keys remain literal in forms.
- `:` opens a command line. `:set editor <command>` (or `editor=<command>`)
  changes the session editor; `:w` or `ZZ` writes it to `config.yaml`.
  `:set editor?` shows it.
  `:help` lists the commands. Invalid commands leave the prompt open for editing.
- Time cells containing any exact overlap turn solid white (RGB 255,255,255), across
  their full width and day height, including under the cursor. Titles use black
  text on white; partial-edge glyphs cannot leave colored slivers in those cells.
  Grid strokes and day rules retain their original colors; there is no `!` badge.
  Days retain equal heights and one lane. Hovering
  multiple candidates shows their count, active position, exact times and title
  in the footer. `c` cycles candidates, including during search; without a search,
  `n` remains an alias. The first candidate is hovered automatically; movement
  resets cycling. Merely sharing a coarse cell without intersecting exact times
  shows “Cell” rather than “Overlap” and no conflict marker. The hovered block
  paints last. Covered titles reflow into the largest unobscured fragment, without
  painting over another block's fill or boundary. Move, new-event and task-block
  previews participate in conflict marking, excluding a moved block's original
  position. The now underline stays visible without changing the white fill.
  There is no separate
  selection mode, extra lane, collision-prevention rule or allocation change.
  `tests/overlaps.rs` covers exact geometry, rendering, cycling/search, previews,
  recurring exceptions and targeted mutation/save/undo.
- Stretch chooses the edge by the hovered cell's center relative to the
  event midpoint. A tie, including a one-cell event, chooses the end. Each
  adjustment updates the buffer and adds one undo entry. Space or Escape exits
  stretching and keeps changes.
- `a` previews one time cell. `h`/Left extends earlier; `l`/Right extends later
  (`H`/`L` also work). The initial cell stays included: reversing direction shrinks
  to it, then grows on the other side. The cursor follows the active edge and pans
  the viewport. Sizing stays within the day; an off-grid cursor near midnight shifts
  earlier to fit the initial whole cell. `a` or Enter opens details with the chosen
  span. The preview never writes to disk or history; Escape discards it.
  Task `A` instead opens a movable named preview, initially sized to remaining
  unblocked minutes (full estimate when already allocated), capped at 24 hours.
  Near midnight its start shifts earlier rather than truncating the duration.
  Preview movement/resizing changes no records or undo history until placement.
- All text prompts use shared, grapheme-aware Vim input, initially in Insert mode.
  Native terminal cursor shapes follow the mode: Insert beam, Normal/Visual block,
  Replace underline, even on empty fields. Normal mode does not simulate a cursor
  by reversing glyphs; only Visual selections reverse cells. Terminal-default
  shape is restored outside input, during editor handoff, and on exit/unwind.
  Escape enters Normal mode; Escape again discards. Visual/Replace mode and
  pending operators/counts are cancelled first. Normal supports h/l, w/b/e and
  W/B/E, 0/^/$, i/I/a/A, d/c/y with motions and counts, dd/cc/yy, x/X, D/C,
  s/S, r, v/V, p/P, and local u/Ctrl-R undo/redo. Text objects compose with
  d/c/y and Visual selection: iw/aw, iW/aW, quotes/backticks, nested ()/[]/{}/<>
  pairs, including b/B aliases and counts. Character searches f/F/t/T, ;/,
  repeats and % pair matching work as motions and operator targets. Pending
  object/search keys are never intercepted as field navigation.
  Tab/Shift-Tab switch fields;
  Normal j/k do likewise. Each field retains its cursor and undo history, with
  yanks shared through the system clipboard. Normal `p`/`P` reads the current
  clipboard and pastes after/before the cursor; Visual paste replaces the selection.
  `y` motions, objects and selections export text; deletes/changes leave the system
  clipboard untouched. Multiline paste becomes single-line text, with other control
  characters stripped, and is one undoable edit. Clipboard failures appear within
  the form without losing input or falling back to stale text.
  Native clipboard access is lazy and session-lived (macOS, Windows, X11, compatible
  Wayland data-control); headless library callers use an injectable memory backend.
  Insert supports arrows, Home/End, Backspace,
  Delete, Ctrl-U (clear), Ctrl-W and Ctrl-K. Enter applies to the buffer.
  A carried task prefills the title. Fully allocated tasks can
  still receive another block; unblocked time never becomes negative.
- Cancelling a form returns to the carrying state. Escape from the normal
  calendar cancels carrying. Supporting hints appear only during interactions.
- Deleting a task leaves **all** its linked event files and links intact,
  including future blocks. This avoids discarding scheduled work while the
  intended behavior is still open. Restoring that task restores the allocation
  relationship. Missing task links are inert references, not loading errors.
- `d`/`D` deletes a task and all descendants, including hidden completed work,
  as one validated in-memory change and one byte-exact undo entry. Events and
  links remain intact. Removing a nonempty group through the editor still
  requires moving/deleting its children first. Missing parents leave children visible at the root;
  cycles, invalid parent paths, work-task parents and event links to known
  groups are rejected. Reparenting preserves file identity and event links.
- Task deadlines are dates, not timestamps. All events use the clock times
  written in their files without conversion. Tasks have estimates in whole minutes.
  Finite series allocate the nominal minutes of all unskipped occurrences,
  including past ones; an indefinite linked series fully allocates its task.

## Deliberately deferred

- Direct overnight event inputs. An event may end at 24:00; events crossing
  midnight need two records.
- Subdaily recurrence frequencies, multiple daily start times, and RDATE/EXRULE.
  Unsupported recurrence aliases are rejected.
- Calendar views beyond week/month, direct event manipulation in month cells,
  richer form editing, and automatic file watching.
- Persistent undo/redo, multi-process coordination, and indexing for very
  large calendars. Writes validate the resulting data set before committing;
  navigation and rendering use the in-memory records.
- An independent deadline-only record type or deadline markers on the
  calendar. Deadlines are currently represented by tasks.

## Storage contract

New event and task files use their creation title as the filename, preserving readable
spaces and Unicode while sanitizing path/link delimiters and limiting length.
Duplicate names receive numbered suffixes, considering saved files, pending
changes and case differences. Later title edits keep the filename fixed. Existing
UUID/hand-named events and tasks remain readable. Task links use these stable filenames.

`storage` owns all app-initiated mutations. A change records the path and the
exact contents before and after. Subtree deletion groups multiple file changes
into one undo entry and validates the complete overlay before accepting it. Edits remain in memory until `:w` or `ZZ`;
`ZQ` / `QQ` exits without writing pending changes. A single `Q` or `Z` starts a sequence;
Escape cancels it, and another key resets it and performs its normal action.
Undo and Ctrl-R redo remain available across saves and stage changes in memory.
Redo replays the exact bytes and grouped mutations removed by undo; new edits
clear redo history. Text prompts keep their separate text undo/redo histories.

The intended resulting data is parsed and validated before an edit is accepted,
and again before saving. All pending files are checked for external conflicts
before any are written. Replacements are staged in the same
directory and atomically renamed; new files do not clobber existing paths.
Existing file permissions are retained.

Undo/redo use the same validation and conflict checks as ordinary edits.
History can revisit invalid editor drafts, retaining the last valid view and
blocking saves until repaired or undone. Failed history operations retain their
entries so they can be retried after resolving a conflict. Saving will
not replace a file that no longer matches its pre-edit contents. Each file is
written atomically; an I/O failure during a multi-file save can leave some files
saved, with the remaining edits still pending. Descriptions
and unknown YAML fields round-trip, while YAML comments and formatting are
only guaranteed to survive byte-exact undo. Symlinks in record directories are
rejected. Filenames establish identity; renaming a task's file requires updating
its links manually. Changing a task's title preserves its links.
The `events/` and `tasks/` directories themselves must also be real directories,
not symlinks; startup, reload, and writes check this.

The external editor temporarily takes over the terminal and edits a temporary
Markdown copy of the current buffer. On return, Callen records its change for
undo and reloads the data. Linked events show `task: <task title>` in that copy.
Exact titles are resolved back to stable file links; a blank or missing task
field removes the link. Unchanged names preserve the original reference,
including duplicate titles. New ambiguous names require a specific relative
file link. Unknown names are rejected rather than creating dangling name links.
Merely viewing the copy preserves exact stored bytes and adds no undo entry.
Invalid edits stay pending for correction or undo;
the last valid in-memory data remains visible, and saving fails until corrected.
Reload preserves pending edits and rejects conflicts with external writes.
This prototype expects a single writer. The conflict check is not a
cross-process lock or a guarantee against simultaneous external writes.
