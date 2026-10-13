# Product vision

This is a living record of the user's vision. It is incomplete; unanswered
questions are not implementation decisions.

## Foundation

- A terminal, keyboard-driven calendar replacement.
- Lightning-fast interaction.
- Favor simple operations that compose into fast workflows once keyboard
  controls are mastered. Creating a separate event for a special case should
  be quick and easy.
- Built in Rust with Ratatui.
- Unix-style ownership: events are files that belong to the user.
- Handles events as well as deadlines and tasks, with strong support for both.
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
- `Escape` is the universal way to exit the current interaction: leave a mode,
  dismiss a menu, or cancel carrying a task. Stretch edits are retained on exit;
  handling unfinished input in other interactions remains to be defined.
- `:w` saves all pending changes without exiting. `ZZ` saves and exits; `ZQ` / `QQ`
  exits without saving changes since the last save. These sequences are used
  from the normal view; Escape exits other interactions first.
- Edits stay in memory until an explicit save, including editor changes and
  settings. Ctrl-C exits any interaction without saving.
- `u` undoes the last change, including stretching an event or deleting it.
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
- Titles use multiple lines when needed, wrapping within the event box and
  vertically centering the text. Show an ellipsis when the title still won't fit.
- Event blocks have a coloured fill with the title text inside.
- Event and cursor fills occupy their entire allotted cells without gaps or
  padding. Apply the same bounds to both, preserve the surrounding grid rules,
  and never extend into the next cell. Moving the cursor over an event must
  preserve its title and the backgrounds outside the selected cell.
- Event colours are chosen randomly from the Gruvbox palette; they do not
  represent categories or other meanings.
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
- Events can be viewed across different time spans and in different ways;
  the additional views are still to be defined.
- Movement feels like navigating a spreadsheet, using Vim bindings.
- `h/j/k/l` navigate cells, including empty cells. `w` jumps to the next event's
  start. `b` goes to the hovered event's start first, then the previous event's
  start when pressed there again, including events on other dates.
- `e` jumps to the end of the hovered block.
- `0` / `$` jumps to the first / last time cell of the day.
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
- Pressing `a` starts a new event at the hovered cell. Use `l` to grow its
  duration and `h` to shrink it, then `a` or Enter to open the centred details menu.
- The event creation menu prefills the date and start time from the cell the
  cursor is hovering over.
- Event creation accepts either a duration or an end time to specify the
  event's length.

### Task view

- A tree of task rows, with groups containing estimable steps or smaller groups.
- Match the event view's visual style: thin grid rules, terminal-default text,
  seven evenly spaced rows, and the same subdued gray selection color.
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
- `h/l` collapses/expands groups or moves to the parent/first child. Search
  reveals matches inside collapsed groups.
- `a` creates a task or group; `s` adds a child to the hovered group. Groups
  calculate their estimate and unblocked time from descendant work tasks and
  receive no direct calendar blocks. Each child's unblocked time is calculated
  separately so overbooking one step cannot consume another step's budget.
- Every task has at most one parent; groups can nest and cannot form cycles.
  Each record remains a separate Markdown file with a stable parent link.
- Deleting a nonempty group requires moving or deleting its children first.
- Press uppercase `A` on the hovered task to move to the event view carrying
  that task's data. A visible UI indication shows that a task is being carried.
- In the event view, press lowercase `a` to create an event that allocates time
  to the carried task. The event file contains a link to that task.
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
- Include optional recurrence metadata. Exact field names and task-link and
  recurrence syntax remain open.

### Recurrence behavior

- Allow deletion of a single occurrence of a recurring event.
- Direct calendar controls (`m`, Space, `q`, `d`) affect only the hovered
  occurrence, preserving the root event's date, times and repeat rule.
- Record moved/resized/quantized occurrences as exceptions inside the series
  file, keyed by original source-zone date. Deleting an edited occurrence skips
  its original date so the root occurrence does not return.
- `o` continues opening the series file to edit the root schedule and rule.
- Store skipped occurrences in a skip list within the series file. The exact
  field name and entry syntax remain open.

### Recurrence storage proposal (not yet confirmed)

- Follow the established iCalendar recurrence model used by Google Calendar:
  a series has a first occurrence and a repeat rule, with exclusions for skipped
  occurrences.
- Suggested header field: `rrule: "FREQ=WEEKLY;BYDAY=MO,WE,FR"`.
- Store a recurring series in one file and compute its occurrences for the
  visible time range.
- Provide friendly recurrence inputs in the creation menu that write the rule
  into the file.
- Specify the series time zone so local-time recurrence has explicit meaning.
- Use the skip list for excluded occurrences and source-date-keyed `overrides`
  for individual date/start/end replacements in the series' time zone.
- Reference: [Google Calendar recurrence model](https://developers.google.com/workspace/calendar/api/concepts/events-calendars).
- Reference: [Google Calendar instance edits](https://developers.google.com/workspace/calendar/api/guides/recurringevents).


## Still to explore

- Default visible hours, navigation outside that range, cell sizes, and
  additional event views.
- Exact navigation bindings and the amount of time represented by each cell.
- Event creation inputs and editing behavior.
- Overlap display and navigation without extra rows.
- Stretch-mode midpoint/single-cell behavior and timing of file writes;
  moving whole events.
- Series-wide file editing details and skip-list storage syntax.
- Column widths and column ordering in the four-field task row layout.
- What happens to future linked event blocks and task references in event
  files when a task is deleted; past event blocks are preserved.
- How deadlines, tasks, and scheduled blocks work together beyond the captured
  allocation workflow.
- Whether tasks appear within the event view or in a separate screen, and
  how task navigation and time blocking work.
- Event file format, organization, and preferred-editor configuration.
- Visual style beyond modest event highlighting.

## How to develop this document

Capture the vision through short, concrete walkthroughs and focused questions.
The user has many more ideas; do not treat this document as a complete scope.
