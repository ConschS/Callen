# Month view: architecture and interaction

Implemented alongside the existing week grid. The requested bindings are
`Shift-J` / `Shift-K` for one-week movement and `Shift-M` for month view.
The remaining interactions and layout below are provisional implementation
choices, not new product requirements. See [vision](vision.md),
[prototype decisions](prototype.md), and [key reference](../README.md#keys).

## Why a date overview, not a smaller time grid?

A month contains too many time cells to retain readable timelines at the
44 × 20 minimum terminal size. A conventional seven-column Sunday–Saturday
grid gives each day a stable spatial position and makes weeks recognizable.
Only the four, five, or six weeks containing the selected month are drawn.
Resizing changes cell dimensions, never the date range. Adjacent-month dates
are dimmed; today has a `*` using the computer's local date.

To keep routine classes and work from crowding the at-a-glance overview, month
view omits events using palette colors **0 or 1**. This applies to both one-off
and recurring events, including exceptions and adjacent-month dates; other
recurring colors remain visible. Hidden colors also contribute nothing to counts
or overflow. The filter uses the displayed palette index, including wrapped
legacy indices, and does not change records, week view, search or task allocation.

Each cell contains its date and chronologically ordered visible event titles using
their existing colors. Titles occupy one line, clipped with a grapheme-aware
ellipsis. When visible events exceed the available lines, the last line says `+N`
for **all omitted visible entries**. A small cell may show only a date and count. Counts
refer to display-day occurrences, not series files. Overlaps are listed, not
layered. Events appear on their written dates, without time conversions.
There is no persistent hint bar or separate agenda pane.

## State ownership

- `Screen` still distinguishes Calendar from Tasks. `App::calendar_view`
  (`CalendarView::Week | Month`) is an orthogonal, session-only choice. It is
  neither a new interaction `Mode` nor a third screen: forms, help, commands,
  task switching and carrying remain shared.
- `App::date` is the single selected date. Its containing month is the visible
  month. Crossing into an adjacent month immediately changes the overview.
  `App::time` remembers the week cursor's time; month navigation does not change
  it. `first_date` continues to track the containing Sunday week for drill-down.
- `calendar::Month` computes pure date geometry: month endpoints, padding,
  week count, cell dates and the inclusive occurrence range. Checked arithmetic
  leaves padding beyond Chrono's representable dates blank. App navigation
  retains the existing requirement that a complete detailed week is representable.
- `ui::month` owns only terminal geometry and painting. It requests one bounded
  occurrence window (at most 42 dates) through `App::occurrences`, not directly
  from Markdown or recurrence rules. This reuses skips, exceptions,
  chronological ordering, and revision-based cache invalidation. Colors 0/1 are
  filtered only in this renderer, before title slots and overflow are calculated;
  the shared occurrence cache stays complete. Rendering does not mutate records or cursor state.
- No new file schema, dependencies, recurring instance files, or storage paths.
  Save, undo, editor reload and task allocation retain their existing contracts.

## Navigation and transitions

| Input in normal view | Result |
| --- | --- |
| `M` (Shift-M), on either screen | Open month containing the selected date; repeated M stays there |
| `W` (Shift-W) | Open detailed week containing the selected date |
| `o` / `O` / `Enter` in month | Open the highlighted day's detailed week at the remembered time |
| `h/l`, Left/Right in month | Previous/next date |
| `j/k`, Down/Up in month | Next/previous week |
| `J/K` (Shift-J/K) | Next/previous week in either calendar view and move previews |
| `[/]`, Page Up/Down in week | Previous/next week (unchanged) |
| `[/]`, Page Up/Down in month | Previous/next calendar month |
| `g`, `T` | Go to a date/today, retaining the current calendar view |
| `Tab` / `t` | Switch tasks/calendar, remembering the calendar view |
| `/`, `n/N` with search, `w/b/e` | Event navigation opens the matching detailed week, if a match exists |
| `a` in month | Open selected date's week and begin normal event sizing |
| `Escape` in month | Clear search/carrying as usual; remain in month view |

Month paging clamps the day when necessary: Jan 31 → Feb 28/29 → Mar 28/29.
There is deliberately no hidden preferred day-of-month anchor. Year boundaries
and leap years use Chrono's calendar arithmetic, not fixed 30-day offsets.

Month cells select **dates, not events**. `hovered_occurrence` returns none there;
`d`, `m`, Space and `q` cannot target an invisible event at the remembered
time. `0/$` and `n` without a search have no effect in month. Use `o`, `O`, or
Enter to inspect the day, then the existing week controls to edit an event.
In month, `o` opens the day, never the external editor; in week/tasks, its
existing editor behavior is unchanged. Search/event jumps explicitly focus an
occurrence in week view before resolving overlaps. No second event selection
index is needed, and occurrence identity stays `(file, source date)`.

View switches apply only in Browse mode. They never interrupt sizing, move
previews, stretching, help or form input. Both uppercase terminal characters and
lowercase-plus-SHIFT reports are recognized for J/K/M/W outside forms. Uppercase
letters in text fields retain their normal input semantics. Tasks' `j/k` still
move one row; J/K do not change their date or selection.

Task `A` always opens week view with a named, movable preview of its remaining
allocation, even when returning from month view. Enter/`a` places it directly;
Space toggles resizing and `o` opens optional details. Cancelled optional details
retain carrying in Browse; from there users can visit month, select a date and
press `a` for ordinary week sizing and the prefilled form. Escape from the task
preview itself cancels carrying without changing records.

## Deliberately not included

- Selecting, moving or resizing events directly inside a month cell.
- An agenda panel, all-day event model, task deadline markers or week numbers.
- Persisting the chosen view or a configurable first weekday.
- Year/multi-month views or automatic event list scrolling inside a day.

If direct month editing is added later, define visible occurrence selection and
modal movement semantics first; do not infer an event from the hidden time
cursor. Keep geometry and rendering separate from mutation logic.

## Verification

[tests/calendar_views.rs](../tests/calendar_views.rs) covers week aliases and
move previews, modal isolation, four/five/six-week geometry, leap/year boundaries,
month clamping, date/search/task integration, safe drill-down and creation,
minimum-size/Unicode/overflow rendering, recurrence segments and exceptions,
cache refresh after edits/undo/reload, and supported date limits. Color-filter
regressions cover all sizes/counts, legacy indices, recurring exceptions/padding,
week/search/allocation preservation, and refresh after edit/undo/redo/reload.
[tests/terminal_month_smoke.py](../tests/terminal_month_smoke.py) exercises uppercase
keys, month navigation, creation, task carrying, resizes and save/discard through
the real terminal. See [verification](verification.md) for commands.
