# Subtasks

Implemented 2026-10-12 following approval of the recommended plan.
This records the hierarchy, budgeting, completion and interaction decisions.

## Purpose

Break a large undertaking into measurable chunks with verifiable outcomes,
estimate and schedule those steps, and see the resulting project budget.
A project can contain steps or smaller groups of steps. Containment does not
imply an execution dependency.

Each work task has an estimate and an explicit or inherited deadline. Each
calendar event links directly to one work task. The estimate is a guess about
time needed to achieve the outcome, not the definition of completion.

## Model

- A work task has an estimate and can receive calendar blocks.
- A group has children and calculates its totals from descendant work tasks.
  It has no separate estimate and cannot receive blocks directly. General work
  can be a child such as “Planning” or “Coordination.”
- Every record has at most one parent. Groups can nest; cycles are invalid.
- Keep explicit group records, including when empty, so removing the last child
  does not unexpectedly turn a project into a work task.
- Roots retain a required deadline. Children inherit the nearest ancestor's
  deadline unless they specify their own. An explicit child deadline remains
  fixed when its parent's deadline changes. Display the effective deadline.
- Existing task files stay ordinary root work tasks without a migration.

## Estimates and allocation

For each unfinished work task:

`unblocked = max(estimate - linked event allocation, 0)`

For each group:

`estimate = sum(descendant work-task estimates)`

`unblocked = sum(descendant work-task unblocked time)`

Calculate each work task once, regardless of nesting. Do not subtract total
allocation from total estimate: an overbooked step must not absorb another
step's unscheduled budget. Allocation keeps its existing semantics, including
past blocks, finite recurrence, skipped dates and occurrence overrides.

Example: research estimated at 2h with 3h allocated has 0h unblocked; writing
estimated at 3h with no blocks has 3h unblocked. The parent shows a 5h estimate
and 3h unblocked.

Scheduled time remains distinct from completion. A fully allocated task can
still be unfinished because its outcome has not yet been achieved. Users can
revise that same task's estimate and allocate additional blocks until it is done.
For example, a two-hour draft block produces only an introduction. Keeping the
block and raising the estimate from two to three hours exposes one more hour
to schedule; it does not change the outcome required for completion. See the
[recovery walkthrough](vision.md#recovery-the-outcome-is-not-there-yet).

## Completion

Retain completed work tasks with a completion flag, hide them
by default, and allow showing and reopening them. Their estimates remain in
project totals, but they contribute zero unblocked time. Derive group completion
from its children; an empty group is not complete. Completion must leave all
calendar blocks and links intact. Do not silently cancel future blocks.

Completion uses `x`. Deletion remains available with `d` and removes that
step from project totals while preserving its event files.

## Markdown storage

Keep one readable Markdown file per record in the existing flat `tasks/`
directory. Hierarchy comes from links, not folders. Example:

`tasks/Launch Callen.md`:

```yaml
---
title: Launch Callen
kind: group
deadline: 2026-11-01
---
```

`tasks/Write documentation.md`:

```yaml
---
title: Write documentation
parent: ./Launch Callen.md
minutes: 180
---
```

Missing `kind` means an ordinary work task. Omitted child deadline inherits.
An optional `completed: true` defaults to false. Group totals are calculated;
never serialize duplicate totals.

Calendar events still link directly to work tasks with the existing
`task: ../tasks/Write documentation.md` format. No event schema change is needed.
The temporary `o` editor copy shows readable parent names, resolves them
back to stable file references, and accepts project paths or explicit links for
duplicate names. Markdown bodies and unknown metadata survive.
Changing a title does not rename a file. Directly renaming files outside Callen
still requires updating links; automatic Obsidian rename tracking is separate.

## Task view and keyboard workflow

Keep the existing table and four columns. Use indentation and a small disclosure
marker in the title column; show calculated totals on group rows. Roots and
siblings sort by effective deadline, with children kept beneath their parent.
Fill the available height with uniform rows, each two terminal lines tall (one
on short terminals), with whole-row selection. Only a leftover line stays below
the table; longer trees scroll.
Groups start collapsed; expansion is session-only.

Task-view bindings:

- `j/k`: previous/next visible row; `gg/G`: first/last visible row.
- `l`/`L`: toggle a group open/closed without moving selection; `j` enters revealed children.
- `h`: collapse a group, or go to the parent.
- `a`: create a root task or group using a type choice in the form.
- `s`: add a child to the hovered group. The form can create a step or subgroup.
- `A`: open week view with the work task's named remaining-time block already
  visible. Move with `h/j/k/l`, toggle resizing with Space, and place with Enter
  or `a`. `o` opens optional details. On a group, expand it and explain that a
  step must be selected.
- `o`: edit the selected record, including its parent relationship.
- `x` toggles completion on a work task;
  `:set show-completed true/false` controls visibility.

Search task titles, including collapsed children and completed tasks when shown,
and reveal a matching task's ancestors. Keep selection tied to the file when sorting, expanding,
reparenting or undo changes row positions. Completing a hidden row should focus
the next visible sibling or parent.

## Existing work and deletion

An existing task can move beneath a newly created group by changing its parent;
its filename and linked events remain intact. Avoid silently converting a
scheduled work task into a group. A later explicit split operation could
redistribute its estimate and events with one grouped undo.

`d`/`D` deletes a work task or a whole project subtree while preserving all linked
events. Include nested groups and hidden completed tasks. Validate the whole
multi-file change before staging it, and restore every prior record exactly
with a single undo. Changes remain in memory until explicit save. The external
editor's single-file deletion still rejects a nonempty group.

Reject self-links, cycles, invalid parent paths, and an existing work task used
as a parent. A missing parent leaves its children visible at the root
with an unresolved-parent indication, accommodating temporary sync gaps.
An event link to a known group produces a validation error.

## Implemented sequence

1. Add optional parent/group metadata, deadline inheritance, hierarchy
   validation and calculated totals. Preserve existing file compatibility.
2. Add visible tree rows, stable selection, expansion/navigation and search.
3. Add group/child creation and friendly parent editing; retain scheduling,
   occurrence edits, explicit save and exact undo behavior.
4. Add completion retention, documentation and a demo project.

All four phases are implemented. Regression coverage is in `tests/subtasks.rs`
and the real terminal walkthrough is `tests/terminal_subtasks_smoke.py`.

Verify nested totals without double counting; overallocated children; inherited
and explicit deadlines; recurring allocations; missing parents and cycles;
duplicate titles; reparenting without event relinking; collapsed-tree search;
completion/deletion and undo; save/discard/restart; and terminal resizing.

Dependencies between steps, automatic scheduling, multiple parents, additional
bulk subtree actions and automatic splitting of existing scheduled tasks can follow
after this initial workflow works well.
