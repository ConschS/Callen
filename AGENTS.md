# Working on Callen

## Understand the purpose first

Callen connects **what needs to get done** with **the time needed to do it**.
A deadline says when work must be finished, but does not reserve time for it.
Users allocate that time through multiple linked calendar events leading up to
completion before the deadline.

The task list and calendar are two views of the same planning problem, not
independent products. A keyboard-first terminal interface and user-owned
Markdown files support that purpose; they are not the whole product vision.

Read these before changing behavior:

1. [Product vision](docs/vision.md): purpose, user intent, and open questions.
2. [README](README.md): current user workflows, controls, and file format.
3. [Prototype decisions](docs/prototype.md): implemented choices and limits,
   not amendments to the vision.

For hierarchy/allocation work, also read [subtasks](docs/subtasks-plan.md).
For calendar-view work, read [month-view decisions](docs/month-view.md).
[Verification](docs/verification.md) records the prototype requirement audit.

## Preserve the mental model

- Tasks describe verifiable outcomes. Subtasks break larger undertakings into
  measurable chunks that can each be estimated and allocated. Deadlines say by
  when; time estimates are revisable guesses, not measures of accomplishment.
  Linked events allocate time to specific calendar spans.
- One task can have several linked blocks. Standalone appointments remain valid
  without task links.
- Unblocked time is an allocation budget, **not progress or actual time worked**.
  For an unfinished work task it is the estimate minus linked allocation,
  floored at zero. Past blocks count too; time passing does not free allocation.
- Fully allocated does not mean complete. Users check the intended outcome and
  explicitly record completion. Do not infer completion from elapsed events or
  hours spent. Verifiable outcomes are authoring guidance, not a requirement for
  automated verification or a new structured completion-criteria field.
- When a block is insufficient, users can increase the unfinished subtask's total
  estimate and allocate more blocks to that same subtask. For example, retaining
  a past two-hour block and raising the estimate to three hours exposes one hour
  to allocate. Do not require a replacement task or treat partial output as an
  automatic percentage of time completed.
- Users can separately correct blocks when plans do not happen. A block spent
  working need not be shortened merely because it produced less than expected.
  Keep allocation consistent when estimates, links, or blocks change.
- Groups aggregate descendant work tasks. Allocate events to work tasks, not
  groups; overbooking one step must not consume another step's budget.
- Planning blocks before the deadline is the intended workflow, not an existing
  enforcement rule. The prototype counts linked allocation regardless of its
  position relative to the deadline. Do not silently change that calculation.

Do not infer automatic scheduling, dependencies, deadline-feasibility checks,
or a new deadline record type from this purpose. Ask focused questions when a
product decision is unresolved instead of inventing requirements. Preserve the
distinction between confirmed intent, prototype choices, and proposals in docs.

## Implementation guardrails

- Keep interaction fast, keyboard-driven, and visually minimal. Supporting UI
  appears when requested, not as permanent surrounding chrome.
- Records belong to the user: preserve Markdown descriptions, unknown metadata,
  stable file links, and ordinary external-editor workflows.
- App-initiated mutations belong in `storage`. Changes remain in memory until
  explicit save; preserve undo, discard, and external-conflict behavior.
- Keep allocation/domain rules separate from input handling and rendering.
  See the README's Development section for the module map and full checks.
- Test the affected workflow, including allocation and persistence when relevant,
  rather than only its appearance. Useful baseline checks for code changes:

  ```sh
  cargo fmt --check
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked
  ```

Keep documentation centered on why a workflow exists before listing its keys
or implementation details. Use the proposal example in the vision as a simple
check: can the user connect one deadline and estimate to several work blocks,
see what is still unallocated, and revise the plan without confusing allocation
with completion?
