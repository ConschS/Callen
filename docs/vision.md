# Product vision

This is a living record of the user's vision. It is incomplete; unanswered
questions are not implementation decisions.

## Purpose: connect deadlines to time

Callen connects what needs to get done with the time needed to do it. A deadline
says when something must be finished; it does not reserve time for the work.
The user plans that work through multiple calendar blocks leading up to the
deadline.

The calendar and task list are not unrelated features. They are two views of
the same planning problem: **what needs doing, by when, and where will the time
come from?** Being a fast terminal calendar is how Callen supports that workflow,
not the whole purpose of the project.

### Mental model

- A **task** describes work with an outcome the user can verify.
- **Subtasks** break a larger undertaking into measurable chunks of work, each
  with a checkable outcome. These chunks can be estimated and allocated.
- A **deadline** says when the work must be finished.
- An **estimate** is a revisable guess about how much time the work needs, not
  a measurement of how much has been accomplished.
- A **linked event** allocates a specific span of calendar time to a task.
  One task can have multiple blocks across different days.
- **Unblocked time** is the portion of an unfinished task's estimate not yet
  allocated to linked events. It is an allocation budget, not a measure of
  progress or time actually worked.
- **Completion** means the intended outcome has been achieved. The user checks
  that outcome and records completion. Putting enough hours on the calendar or
  spending those hours does not prove the work is finished.
- **Groups** organize work into measurable, estimable steps. Their totals connect
  a larger undertaking to the time allocated to those steps.

Ordinary appointments still belong on the calendar and need not link to tasks.
This model does not require every event to serve a deadline.

### A concrete walkthrough

A proposal is due Friday. Create a group with that deadline and break it into
subtasks with verifiable outcomes:

- Research: the required sources are collected; estimate one hour.
- Draft: a complete first draft exists; estimate two hours.
- Revise: the review comments are addressed; estimate one hour.

Allocate a research block on Monday, a draft block on Wednesday, and a revision
block on Thursday, each linked to its own subtask. The group shows a four-hour
estimate. After scheduling only research, it has three hours unblocked. After
scheduling all three steps, it has zero unblocked time, but that does not make
the proposal complete. Completion depends on the outcomes, not those hours.
Each subtask can also receive multiple blocks rather than one continuous block.

### Recovery: the outcome is not there yet

After Wednesday's two-hour draft block, only the introduction is written. The
block was spent working, but the draft's outcome has not been achieved. Even
if the result feels like only “half an hour's worth of work,” that is not a
completion measurement Callen should derive from the clock.

Keep the subtask unfinished. If the user judges that another hour is needed,
raise its total estimate from two to three hours. The past two-hour block stays
allocated, leaving one hour unblocked. Add another block linked to the same
subtask before the deadline. The group's estimate becomes five hours, and the
other subtasks' budgets are unchanged. Reassess and allocate more time as needed;
mark the draft complete when a complete first draft actually exists.

The additional hour is a fresh estimate, not a formula converting partial output
into remaining time. An underestimated block need not be shortened to represent
output: time spent and results achieved are different things. If the block was
not used for the work, shortening or deleting it is a separate correction that
makes its allocation available again.

### What this means for development

Features should preserve the connection between work, deadlines, estimates,
and calendar allocation. Do not treat the task view as an unrelated to-do list,
or assume that rendering event blocks is the entire product.

The user chooses when to allocate time. This purpose does not establish
automatic scheduling, dependency management, or deadline-feasibility checks as
requirements. The prototype currently stores deadlines on tasks as dates; a
separate deadline record or calendar marker is not implied by this mental
model. See [prototype decisions](prototype.md) for current behavior and limits,
and [AGENTS.md](../AGENTS.md) for development guidance.

## Foundation

- A terminal, keyboard-driven calendar replacement.
- Lightning-fast interaction.
- Favor simple operations that compose into fast workflows once keyboard
  controls are mastered. Creating a separate event for a special case should
  be quick and easy.
- Built in Rust with Ratatui.
- Unix-style ownership: events are files that belong to the user.
- Handles ordinary events and work toward deadlines, connecting tasks and their
  estimates to allocated calendar time.
- The user's frustration with existing calendars is that they are bloated
  web apps designed around mouse interaction, with cluttered and confusing
  interfaces. This program should feel lightweight, work naturally from the
  keyboard, and present a clear, uncluttered interface.
- Keep the UI minimal and inherit the terminal's background and normal text
  styling. Do not apply an application-wide colour theme or font emphasis.
- Supporting UI appears only when requested. The default event view shows the
  calendar itself, without persistent key hints, status bars, task panes, or
  other surrounding UI. User-invoked interactions can show their relevant UI,
  including the event creation menu and the carried-task indication.
- Show a subtle unsaved-changes indicator without introducing a status bar.
- `Escape` is the universal way to exit the current interaction: leave a mode,
  dismiss a menu, or cancel carrying a task. Stretch edits are retained on exit;
  text input follows Yazi-style Vim modes: Escape enters Normal mode (or cancels
  a pending text operation); Escape in idle Normal mode discards the prompt.
  Every text field starts in Insert mode and supports Vim motions and editing.
  In Normal mode, `p`/`P` paste from the system clipboard; `y` motions such as
  `yy` and `yiw` copy to it for use in other applications.
- `:w` saves all pending changes without exiting. `ZZ` saves and exits; `ZQ` / `QQ`
  exits without saving changes since the last save. These sequences are used
  from the normal view; Escape exits other interactions first.
- Edits stay in memory until an explicit save, including editor changes and
  settings. Ctrl-C exits any interaction without saving.
- `u` undoes the last change, including stretching an event or deleting it.
  `Ctrl-R` redoes an undone change. A new edit clears redo history; both undo
  and redo stay in memory until explicit save.
- In stretch mode, each `h`/`l` adjustment is an individual change: one undo
  reverses the latest adjustment, not the entire stretch session.

## Views

The initial concept has separate event and task screens. The task view may
instead be included within the event view; that decision remains open.

### Event view

- The primary layout shows one week; two weeks at once is too cluttered.
  Resizing should not add more weeks. Use narrow, character-like time cells
  and give the days vertical space, avoiding a wide, flat strip of calendar.
- Days of the week are listed vertically on the left. Time runs horizontally
  to the right, with event blocks placed along each day's timeline.
- Event blocks display only the event title for now.
- People and agents should prefer event titles of roughly 8–10 characters when
  practical; this is guidance, not an enforced limit. Longer labels can be hard
  to read even in three-hour blocks. Use recognizable short labels, keep details
  in notes, and mark uncertainty compactly (for example, `M100 !3h?` for an
  unconfirmed three-hour duration). Notes should distinguish confirmed times
  from estimates. See [the title guidelines](../README.md#short-readable-event-titles).
- Titles use multiple lines when needed, wrapping within the event box and
  vertically centering the text. Show an ellipsis when the title still won't fit.
- Event blocks have a coloured fill with the title text inside.
- Event and cursor fills occupy their entire allotted cells without gaps or
  padding. Apply the same bounds to both, preserve the surrounding grid rules,
  and never extend into the next cell. Moving the cursor over an event must
  preserve its title and the backgrounds outside the selected cell.
- Event creation offers an editable color index (0–9) with palette swatches and
  a default of 2 (red) from a ten-colour warm earth-tone
  palette (`#9D6036`, `#69503B`, `#B23B2B`, `#A35A49`, `#211A14`, `#A44D22`,
  `#43382C`, `#873128`, `#806027`, `#6B392C`); indices 0, 1, and 2 are
  orange-brown, tan, and red. Users choose colors; indices 0/1 are used for routine
  classes/work and omitted from the month overview, without changing allocation.
  Color 2 means a novel or exceptional event outside the normal recurring schedule.
  Color 3 means something enjoyable, such as eating, and can recur as part of that
  schedule. These are user authoring conventions, not automatic classification
  or rules that infer recurrence, allocation, or completion.
- Cell grid lines are barely visible, providing subtle structure. Draw both
  horizontal and vertical boundaries continuously. The cursor fills the selected
  cell up to its boundaries, with the grid strokes visible over its background.
- Hour boundaries must be visibly brighter than the 15-minute dividers between
  them. Keep the hour lines at their current light brightness and make the
  quarter-hour lines dimmer. Heavier strokes alone do not satisfy this requirement.
  Preserve this brightness distinction while keeping horizontal day separators
  and vertical time dividers continuous, without isolated bright segments at
  crossings. Fixing crossings must not flatten all grid lines to one brightness.
- Overlapping events must not expand a day into multiple rows. How overlaps
  are displayed and navigated remains open; this does not establish a ban on
  overlapping events.
- By default, show less than the full 24-hour day so sleeping hours do not take
  up unnecessary screen space. Default to 7am–10pm; the visible time range is
  user-configurable. Use 12-hour time with am/pm in the UI.
- Shift-M opens a month view. Its initial architecture and layout are
  provisional choices documented in [month-view decisions](month-view.md).
  Events can be viewed across different time spans and in different ways;
  views beyond week/month remain to be defined. Month view should omit colors
  0/1 from both titles and counts to keep routine classes and work from crowding
  the overview. Those events stay visible in week view and retain their allocation.
- Movement feels like navigating a spreadsheet, using Vim bindings.
- `h/j/k/l` navigate cells, including empty cells. `w` jumps to the next event's
  start. `b` goes to the hovered event's start first, then the previous event's
  start when pressed there again, including events on other dates.
- Shift-J moves down one week; Shift-K moves up one week, including month view.
- In month view, `o` / `O` opens the highlighted day in the detailed calendar.
- `e` jumps to the end of the hovered block.
- `0` / `$` jumps to the first / last time cell of the day.
- Show a now indicator quantized to the 15-minute grid. Keep it distinct from
  the keyboard cursor and preserve event text and fills.
- Time cells use 15-minute intervals by default. Events may start or end at any
  minute; the grid must not implicitly quantize their times. Draw partial-slot
  blocks to the terminal's available resolution and show exact times when hovered.
- `q` explicitly quantizes the hovered event to the nearest grid boundaries,
  with ties going later and a minimum duration of one slot. `u` restores its
  original times. `ZZ` saves and quits; `ZQ` / `QQ` or Ctrl-C quits without saving.
- Weeks start on Sunday. `g` opens a centred date-entry box. Confirming the
  input selects that day within its Sunday–Saturday week.
- Entering a year is optional: month and day use the current year, with an
  explicit year accepted when wanted.
- `/` starts a title search; Enter goes to a match and `n` cycles through
  matches, following Vim-style navigation.
- `:` opens a command prompt; `:set editor <command>` changes the editor for
  the session. `:w` or `ZZ` saves the setting.
- There is no separate event-selection step or state: the keyboard cursor
  hovers over cells. When the current cell contains an event, that event
  highlights modestly.
- Pressing `o` opens the file containing that event's information in the user's
  preferred editor.
- Pressing `Space` while hovering over an event enters stretch mode; `h` and
  `l` move the active boundary left and right. Hovering on the left side of
  the block changes the start time; hovering on the right changes the end time.
  `Space` again or `Escape` exits stretch mode and keeps the changed times; it does not revert
  them. Midpoint/single-cell behavior and the timing of file writes remain open.
- Pressing `d` while hovering over an event deletes it. For a recurring event,
  it deletes only the hovered occurrence, preserving the rest of the series.
- Events can recur.
- Pressing `a` starts a new event at the hovered cell. Use `h` to extend it
  earlier or `l` to extend it later, so a block can be built backwards from an
  appointment as well as forwards. Reversing direction shrinks it to the initial
  cell, then grows it on the other side. Press `a` or Enter for the centred details menu.
- The event creation menu prefills the date and start time from the cell the
  cursor is hovering over.
- Event creation accepts either a duration or an end time to specify the
  event's length.

### Task view

- A tree of task rows, with groups containing estimable steps or smaller groups.
- Use a readable spreadsheet layout: thin grid rules, terminal-default text,
  subdued gray selection, and a little breathing room between tasks. Show fewer
  tasks than a wall of single-line rows, but more than the original seven.
- `t` and Tab switch between task and event views. Use uppercase `T` for today.
- Each row has four fields: task title, time, unblocked time, and deadline.
- Root tasks and groups have deadlines. Children inherit their parent's deadline
  unless they set an explicit one.
- `x` completes or reopens an individual step. Completed tasks stay in Markdown,
  hidden by default, and remain in project estimates with zero unblocked time.
  `:set show-completed true/false` controls visibility. Groups calculate their
  completion from their children; empty groups remain unfinished.
- Deleting a task preserves its past event blocks in the calendar.
- Roots and siblings are sorted by effective due date, earliest first, with
  children kept beneath their parent.
- Time is the task's total estimated duration. Unblocked time is the portion
  of that duration not yet allocated to linked calendar events. For example,
  a two-hour task with 30 minutes scheduled shows `2h` and `1h 30m` respectively.
- The title is on the left and occupies exactly 50% of the table width, rounded
  to terminal columns. Time, unblocked time, and deadline share the other half.
  Long titles stay inside their column; resizing must preserve this proportion.
- Enter how long a task takes, then block out that amount of time.
- Use `j` and `k` to move down and up through task rows, hovering over a task.
- `gg` / `G` jumps to the first / last task.
- Groups start closed. `l` toggles a group open/closed; `h` collapses or moves
  to the parent. `j/k` navigate revealed children. Search reveals matches inside
  collapsed groups.
- `a` creates a task or group; `s` adds a child to the hovered group. Groups
  calculate their estimate and unblocked time from descendant work tasks and
  receive no direct calendar blocks. Each child's unblocked time is calculated
  separately so overbooking one step cannot consume another step's budget.
- Every task has at most one parent; groups can nest and cannot form cycles.
  Each record remains a separate Markdown file with a stable parent link.
- `d`/`D` deletes a whole project/task subtree without first deleting its children.
  One undo restores the whole subtree; calendar events remain intact.
- Press uppercase `A` on a work task to open week view with a named block for
  its remaining work already visible. Subtasks usually fit in one sitting: move
  the whole block to the desired time, shrinking it only when planning part of
  that work. Placing the block creates an event linked to that task.
- Move the preview with `h/j/k/l`, toggle resizing with Space, and place with
  Enter or `a`. Optional details are available with `o`; no form is required.
- Carrying ends after the first linked event is created.
- `Escape` cancels carrying a task before creating an event.
- Users can also attach an event to a task by editing the task link directly
  in the event file.
- On returning to the task view, the task's unblocked time has decreased by
  the time allocated to the linked event. This tracks time blocked out for the
  task, not task completion.
- Users handle unfinished work by correcting past blocks to reflect what
  actually happened: shorten a block to the time spent, or delete it with `d`
  if no work happened. The removed allocation becomes unblocked time again.
- Alternatively, users can increase the task's total time to budget additional
  work while leaving past blocks intact. For example, if a four-hour task had
  a two-hour block that was not used, changing the task to six hours restores
  two hours of unblocked time.
- Tasks have their own screen; the visible rows follow the selected task when
  the list is longer than the available rows.

## Event files

- Use Markdown files with YAML front matter: facts appear at the top as
  colon-separated keys and values, with Markdown prose below.
- Include the title, date, start time, and end time.
- A description follows the facts. It is optional, but expected to be used often.
- An event can optionally contain a task link that users can edit directly.
- New event and task filenames come from their creation title so they are readable in a
  Markdown vault. Handle unsafe characters and duplicate names without overwriting.
- Include optional recurrence metadata. Markdown must accept the same readable
  repeat descriptions as the creation form, such as `weekly`, and new events
  should retain that input rather than exposing an encoded RRULE. The prototype
  uses `repeat` and optional `repeat_end`; legacy RRULEs remain compatible.

### Recurrence behavior

- Allow deletion of a single occurrence of a recurring event.
- Direct calendar controls (`m`, Space, `q`, `d`) affect only the hovered
  occurrence, preserving the root event's date, times and repeat rule.
- Record moved/resized/quantized occurrences as exceptions inside the series
  file, keyed by original occurrence date. Deleting an edited occurrence skips
  its original date so the root occurrence does not return.
- `o` continues opening the series file to edit the root schedule and rule.
- Store skipped occurrences in a skip list within the series file. The exact
  field name and entry syntax remain open.

### Recurrence storage proposal (not yet confirmed)

- Follow the established iCalendar recurrence model used by Google Calendar:
  a series has a first occurrence and a repeat rule, with exclusions for skipped
  occurrences.
- The earlier raw-RRULE header suggestion is superseded for ordinary authoring
  by the confirmed readable-input requirement above (for example,
  `repeat: weekly on mon,wed,fri`). RRULE syntax remains an advanced option.
- Store a recurring series in one file and compute its occurrences for the
  visible time range.
- Provide friendly recurrence inputs in the creation menu and preserve them in
  the file; recurrence expansion may compile them internally.
- Events use the date and clock times written in their files. Do not offer
  timezone settings, conversions, or recurrence-only timezone requirements.
  Today and now use the computer's local clock. No event, task or configuration
  file needs timezone metadata; modernization should remove it without changing
  the written dates or clock times.
- Use the skip list for excluded occurrences and original-date-keyed `overrides`
  for individual date/start/end replacements.
- Reference: [Google Calendar recurrence model](https://developers.google.com/workspace/calendar/api/concepts/events-calendars).
- Reference: [Google Calendar instance edits](https://developers.google.com/workspace/calendar/api/guides/recurringevents).


## Still to explore

- Default visible hours, navigation outside that range, cell sizes, and
  additional event views beyond week/month.
- Exact navigation bindings and the amount of time represented by each cell.
- Event creation inputs and editing behavior.
- Overlap display and navigation without extra rows.
- Stretch-mode midpoint/single-cell behavior and timing of file writes;
  moving whole events.
- Series-wide file editing details and skip-list storage syntax.
- Column widths and column ordering in the four-field task row layout.
- What happens to future linked event blocks and task references in event
  files when a task is deleted; past event blocks are preserved.
- How to make deadlines and their relationship to scheduled work visible beyond
  the captured allocation workflow; no additional UI or validation is settled.
- Whether tasks appear within the event view or in a separate screen, and
  how task navigation and time blocking work.
- Event file format, organization, and preferred-editor configuration.
- Visual style beyond modest event highlighting.

## How to develop this document

Capture the vision through short, concrete walkthroughs and focused questions.
The user has many more ideas; do not treat this document as a complete scope.
