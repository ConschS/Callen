# Modernizing Callen Markdown files

Keep the user's existing plan intact while making its files easy to read and
edit. Color meanings describe intent; recurrence describes the schedule. Neither
should be guessed from the other. See the [file format and color conventions](../README.md#files)
and [readable recurrence examples](../README.md#moving-and-recurring-events).

## Agent prompt

Copy the following prompt and replace the data-directory placeholder:

```text
Modernize my Callen calendar in <DATA_DIRECTORY>. Read the current Callen README
and docs/markdown-migration.md if available. Work only on this calendar, not
unrelated vault notes. Do not modify application code.

Back up the files outside events/ and tasks/ before editing, or use an existing
version-controlled copy. Ensure Callen is closed so pending edits cannot conflict
with the migration. Preserve the existing plan; ask about ambiguous entries
instead of inventing classifications or schedules.

COLOR CONVENTIONS
- Colors 0 and 1 are normal recurring classes/work. Preserve the existing
  distinction between these two; do not invent which number means which.
- Color 2 means a novel, exceptional, or non-routine event outside my normal
  recurring schedule. It is also Callen's new-event default.
- Color 3 means something enjoyable, such as eating. It can recur within my
  normal schedule. Do not treat every recurring event as color 0 or 1.
- Month view omits colors 0/1 from titles and counts. Colors 2/3 remain visible.
  All colors remain in week view, search, and task-allocation calculations.
- Palette shades 3 and 8 were already swapped in the app: 3 is now #A35A49 and
  8 is #806027. Do NOT blindly interchange stored 3/8 values again. Classify
  by meaning where clear; preserve other colors and flag uncertain cases.
- A color alone is not evidence to add/remove recurrence, change times, or mark
  work complete.

READABLE RECURRENCE
Use the same text as the creation form; FREQ= syntax is no longer necessary:
  repeat: weekly
  repeat_end: 10 times

Supported patterns include daily, weekly, weekdays, monthly, yearly,
every 2 weeks, and weekly on mon,wed,fri. repeat_end is optional: use a count
such as 10 times or an inclusive YYYY-MM-DD date. Omit it for an indefinite
series. For a one-off event, omit repeat and repeat_end.

Convert old rrule/FREQ= metadata into repeat/repeat_end wherever the resulting
occurrence dates are exactly equivalent. For example, FREQ=WEEKLY;COUNT=10
becomes repeat: weekly plus repeat_end: 10 times. Preserve intervals, weekday
selection, occurrence counts, inclusive endings, skips, and original-date-keyed
overrides. Skipped occurrences still consume positions in an original COUNT;
do not subtract skips from the count. Do not split a series into duplicate files.

Use only one pattern header: repeat is preferred; rrule is a supported legacy
alias, including rrule: weekly. Advanced RRULEs remain supported when a readable
pattern cannot express the exact schedule. Retain and flag those rather than
silently simplifying them or changing their occurrences.

NO TIMEZONES
No event, task, or config.yaml needs timezone metadata. Remove obsolete timezone
fields throughout this calendar. Keep every written date, start, end, and override
time unchanged. Do NOT convert offsets, shift to UTC, or apply daylight-saving
adjustments. Events use their written wall-clock times; today/now use the
computer's local clock. Do not introduce timezone fields for recurrence.

PRESERVATION AND VERIFICATION
Keep filenames and stable task/parent links, Markdown descriptions, unrelated
metadata, deadlines, estimates, completion flags, and recurrence exceptions.
Do not infer completion, progress, or a new allocation budget. Preserve comments
and formatting where practical. Do not guess uncertain times or durations.

Check that occurrence dates and linked allocation are unchanged by the format
migration. Run callen --data-dir "<DATA_DIRECTORY>" --check if the executable is
available. Report changed files, reclassifications, validation results, and any
ambiguous entries or advanced rules left for review. Do not claim checks ran
if they were unavailable.
```
