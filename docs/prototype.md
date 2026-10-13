# Prototype decisions

These are reversible implementation choices for the first prototype, not
amendments to [the product vision](vision.md).

## Implemented slice

- One seven-day view, vertical days, horizontal time. Time slots span two
  terminal characters with thin boundary strokes; day rows share
  the available vertical space.
  It always starts on Sunday. Resizing never adds weeks or widens cells.
- Cell navigation through empty space and events, with horizontal panning and
  week navigation. The default view contains only the calendar.
- Filled Gruvbox event blocks with titles, a modest hovered highlight, and a
  cell cursor. New events receive a random, persisted palette index.
- Titles wrap within each event's available width and height and are vertically
  centered. Long words split as needed; overflowing text ends with an ellipsis.
  Unicode graphemes stay intact, and partial-slot edges retain their fills.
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
  deletion; session undo; preferred-editor integration.
  `m` previews moving an entire event with h/j/k/l (or arrows), including day
  and week changes. `m` or Enter applies one change; Escape cancels and restores
  the cursor. Exact minutes, duration, file identity, metadata and links survive.
  Space or Enter finishes stretching; `a` or Enter finishes sizing a new block.
- Recurring events use one file with `date`, `rrule`, `timezone`, and optional
  source-zone `skips` dates. Occurrences are generated for the displayed range
  and participate in hover, overlap cycling, w/b and title search.
  Daily, weekly, monthly and yearly patterns have friendly creation inputs;
  optional inclusive end dates or counts produce UNTIL or COUNT respectively.
  The first date must fit the rule. Date filters follow iCalendar semantics,
  omitting invalid dates instead of clamping them. Series have explicit IANA
  zones and render in the configurable calendar zone, including DST changes.
  Nonexistent recurring start times are omitted without consuming COUNT.
  Ambiguous times choose the first valid instant; nonexistent end times retain
  nominal duration. Midnight-crossing conversions split into two display rows.
- `d` on a series adds a skip for only the hovered occurrence; `u` restores it.
  Space, m and q affect only that occurrence, including the first occurrence.
  The root date, times, repeat rule and zone remain intact. Source-date-keyed
  `overrides` in the same file store replacement date/start/end in the source
  zone. Exceptions remain navigable outside the original repeat window;
  overlapping exceptions retain distinct identities. Deleting an exception
  removes it and skips its original date. Returning to the original schedule
  removes the exception. `o` continues editing the series; existing exceptions
  retain their own times and must still refer to valid original occurrences.
- A separate task screen with title, estimate, unblocked time, and deadline.
  It shares the calendar's rules, seven-row layout, and subdued gray selection.
  Titles take 50% of the table width; the other fields share the remaining half.
  The list scrolls to keep the selected task visible. `t` or Tab switches screens;
  uppercase `T` goes to today in the calendar. Roots and siblings sort by their
  effective deadline, with indented children kept beneath their parent.
  Carrying a task creates one linked event, then ends.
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
  its Sunday–Saturday week. `/` searches titles on the current screen, ignoring case; Enter
  jumps to the first match. `n` / `N` cycle and wrap through the results.
  Escape from the normal view clears the search.
- `w` jumps to the next event's start in chronological order, including overlaps
  and other dates. `b` first jumps to the hovered block's first occupied cell;
  from there or empty space, it jumps to the previous event's start. Navigation
  stops at either end. A converted block crossing midnight uses its actual
  starting day, preserving the hovered occurrence and overlap selection.
- `e` jumps to the hovered block's last occupied cell, keeping that event hovered
  for end stretching. From empty space or its final cell, jump to the next
  block's end. Recurring blocks use the hovered occurrence, following converted
  blocks through midnight to their actual end.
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
- The first overlapping event under the cursor is hovered automatically.
  Without an active search, `n` cycles events intersecting that cell; moving resets the cycle. The
  hovered block paints last so it becomes visible. There is no separate
  selection mode or collision-prevention rule.
- Stretch chooses the edge by the hovered cell's center relative to the
  event midpoint. A tie, including a one-cell event, chooses the end. Each
  adjustment updates the buffer and adds one undo entry. Space or Escape exits
  stretching and keeps changes.
- `a` previews one time cell. `h/l` size the block, and `a` or Enter opens its details
  form. The preview never writes to disk; Escape discards it.
- Creation forms use Tab/Shift-Tab, append-only input, Backspace, Ctrl-U to
  clear a field, Enter to apply to the buffer, and Escape to discard. A carried task prefills
  the title. Fully allocated tasks can
  still receive another block; unblocked time never becomes negative.
- Cancelling a form returns to the carrying state. Escape from the normal
  calendar cancels carrying. Supporting hints appear only during interactions.
- Deleting a task leaves **all** its linked event files and links intact,
  including future blocks. This avoids discarding scheduled work while the
  intended behavior is still open. Restoring that task restores the allocation
  relationship. Missing task links are inert references, not loading errors.
- Nonempty groups cannot be deleted through `d` or the editor. Move or delete
  their children first. Missing parents leave children visible at the root;
  cycles, invalid parent paths, work-task parents and event links to known
  groups are rejected. Reparenting preserves file identity and event links.
- Task deadlines are dates, not timestamps. Events use local wall-clock times
  for one-off records. Recurring records use source-zone clock times and are
  converted to the calendar zone. Tasks have estimates in whole minutes.
  Finite series allocate the elapsed minutes of all unskipped occurrences,
  including past ones; an indefinite linked series fully allocates its task.

## Deliberately deferred

- Direct overnight event inputs. An event may end at 24:00; source events
  crossing midnight need two records. Zoned display conversions can cross
  midnight without altering those source facts.
- Subdaily recurrence frequencies, multiple daily start times, and RDATE/EXRULE.
  Unsupported recurrence aliases are rejected.
- Additional calendar views, richer form editing, and automatic file watching.
- Persistent undo, redo, multi-process coordination, and indexing for very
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
exact contents before and after. Edits remain in memory until `:w` or `ZZ`;
`ZQ` / `QQ` exits without writing pending changes. A single `Q` or `Z` starts a sequence;
Escape cancels it, and another key resets it and performs its normal action.
Undo remains available across saves and stages a new change to save.

The intended resulting data is parsed and validated before an edit is accepted,
and again before saving. All pending files are checked for external conflicts
before any are written. Replacements are staged in the same
directory and atomically renamed; new files do not clobber existing paths.
Existing file permissions are retained.

Undo uses the same validation and conflict checks as ordinary edits. Saving will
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
