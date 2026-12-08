# Prototype verification

The implementation follows the implemented slice and provisional decisions in
[prototype.md](prototype.md), using [vision.md](vision.md) for the interaction
and visual requirements. Whole-event movement and recurring series are now part
of the implemented slice, following the user's explicit request. Shift-J/K week
navigation and Shift-M month view are also implemented; see
[month-view architecture](month-view.md). Remaining deferrals include direct
overnight inputs, subdaily/multiple-time recurrence, views beyond week/month,
automatic watching, persistent undo/redo and independent
deadline records. Invalid or unsupported recurrence metadata is rejected rather
than silently treated as a one-off event.

The executable is Rust with Ratatui. It runs against user-owned Markdown files
without a server or account. Both a disposable demo and a persistent data
directory are available. The walkthrough and key reference are in the README.

## Requirements and evidence

The named regressions below live in [tests/workflows.rs](../tests/workflows.rs),
[tests/move_and_recurrence.rs](../tests/move_and_recurrence.rs), and
[tests/subtasks.rs](../tests/subtasks.rs), and
[tests/calendar_views.rs](../tests/calendar_views.rs), and
[tests/indicators.rs](../tests/indicators.rs).
The implementation references establish behavior beyond individual examples.
Saving now follows the user's explicit update: `:w` saves, `ZZ` saves and exits,
and `ZQ` / `QQ` exits without saving. This supersedes the initial immediate-write behavior.

| Requirement | Current evidence |
| --- | --- |
| Edge-of-day direct manipulation never shows an invalid preview or modal boundary error; day boundaries stop moves at the last valid position; off-grid panning stays cell-aligned; cancelling restores overlap identity | `App::valid_move`, `try_move_date`, `reveal_cursor`, `select_instance`, `stretch`; `tests/interaction_edges.rs` exercises linked blocks, recurring midnight limits, floating clock times, off-grid panning/resizing, overlapping cancellation and stretch bounds |
| Now marker floors to the current quarter-hour on the computer's local clock, clips to visible date/time, never changes cursor or records, preserves event text/fills; coarser grids use containing cell | `ui::draw_at`, `calendar`; `now_floors_to_quarter_hours_and_advances_without_cursor_changes`, `now_uses_local_wall_clock_and_tracks_midnight`, `now_clips_to_visible_week_and_time_and_handles_coarser_grids`, `now_preserves_titles_partial_edges_cursor_fills_and_rule_foregrounds`; `main::run` polls with a one-second timeout for idle refresh |
| Subtle unsaved dot on week/month/tasks derives from pending file differences, includes settings/invalid editor edits, clears on save or exact undo, survives failed saves; drafts do not count | `Store::has_unsaved_changes`, `ui::draw_at`; `unsaved_dot_is_one_subtle_margin_cell_on_every_screen`, `unsaved_state_tracks_pending_differences_not_undo_history_or_drafts`, `invalid_editor_and_failed_save_keep_the_unsaved_indicator` |
| Shift-J/K moves down/up one week, including move previews; accept uppercase or lowercase+SHIFT without intercepting forms/tasks | `shifted_week_keys_navigate_and_move_without_changing_time`, `shifted_week_keys_do_not_intercept_forms_or_task_rows`; month PTY move/undo |
| Shift-M opens month overview; shared date/time, o/O/Enter/Shift-W week drill-down, month paging/clamping, modal isolation, tasks/date/search integration | `month_navigation_preserves_time_clamps_dates_and_returns_to_week`, `month_view_integrates_date_entry_search_tasks_and_modal_input`, `month_is_date_selection_not_hidden_event_selection`, `month_open_day_keys_preserve_cursor_and_do_not_launch_editor`; month PTY creation/carrying |
| Month has four to six Sunday-first weeks; dates, event colors/titles, overflow counts, Unicode clipping and safe date limits; colors 0/1 are excluded from titles/counts only, with week/search/allocation intact | `calendar::Month`, `ui::month`; `month_geometry_covers_four_five_six_weeks_and_leap_years`, `month_renders_every_date_overflow_and_unicode_without_mutation`, `month_navigation_stops_at_supported_date_limits`, `month_omits_colors_zero_and_one_from_titles_and_all_counts_at_every_size`, `month_filter_does_not_hide_week_blocks_search_or_task_allocation`, `month_color_filter_refreshes_after_edits_undo_redo_and_external_reload` |
| Month shares recurrence/cache semantics, including written clock times, skips, moved exceptions in padding, edit/undo/reload invalidation | `App::occurrences`; `month_uses_recurring_wall_clock_events_and_refreshes_after_edits_undo_reload` |
| One Sunday–Saturday week in detailed view, days vertical, time horizontal; resize uses height without extra weeks or wider cells | `CalendarGrid` and `calendar` in `src/ui.rs`; `calendar_stays_one_week_and_uses_terminal_height_after_resizing`, `startup_and_date_jumps_keep_sunday_weeks_for_every_weekday` |
| Default 7am–10pm, configurable 15/30/60 minute cells, narrow-terminal panning and cursor visibility | `Config::default`, `Config::validate`, `App::fit_width`, `reveal_cursor`; `navigation_pans_time_and_crosses_weeks`, `cursor_fills_whole_cell_after_movement_pan_and_resize` |
| Terminal background and text, minimal default calendar, supporting UI only during interactions | `ui::draw`, unmodified default Ratatui styles; `empty_ui_uses_terminal_colours_and_no_font_emphasis` |
| Continuous thin rules with brighter hours, dim quarters, preserved brightness at crossings | `CalendarGrid::time_rule_style`, `draw_edge`, `draw_day_lines`; `grid_crossings_preserve_distinct_hour_and_quarter_hour_brightness` |
| Event fills and subdued cursor occupy the same cell bounds; preserve titles, neighboring fills and day rules | `paint_event`, `paint_fill`; `events_fill_their_cells_without_padding_or_reversed_colors`, `cursor_preserves_the_event_title_and_neighboring_backgrounds`, `event_and_cursor_fill_the_same_cells_without_covering_day_rules`, `overlapping_events_do_not_clear_neighboring_backgrounds` |
| Titles inside warm earth-tone blocks; creation offers editable color 0–9 with swatches, draft default 2 (red); routine colors 0/1 omitted from month overview | `Form::event` assigns the default; `Form::submit` validates and preserves the chosen index; `Event.color` is serialized; `palette::EVENT_COLORS` and calendar/month rendering share the palette; `event_palette_uses_warm_earth_tones_without_rewriting_colour_indices`, `new_events_default_to_color_two`, `event_colors_accept_all_ten_indices_and_reject_invalid_input`, `event_color_is_stable_in_a_draft_and_persists_through_save_reload` |
| Titles wrap across each box's width and height, center vertically, split long words, and mark overflow with an ellipsis while keeping Unicode clusters intact | `event_title`, `wrap_event_title`; `event_titles_wrap_and_center_with_resize_without_changing_cursor_or_grid_bounds`, `narrow_event_titles_keep_unicode_clusters_and_mark_only_overflow`; existing partial-edge and overlap regressions remain passing |
| Vim/arrows navigate empty cells and events; weeks pan when leaving their range; T goes to today | `App::calendar_key`, `move_time`, `move_date`, `move_week`; `navigation_pans_time_and_crosses_weeks`, `t_toggles_task_view_and_uppercase_t_goes_to_today`, `navigation_stops_safely_at_the_supported_date_limits` |
| Calendar 0/$ jump to the first/last time cell on the same day, pan into view and reset overlap cycling; tasks gg/G jump to the first/last row and keep it visible; pending g cancels on Escape or another action; calendar g and literal form text remain intact | `calendar_key`, `task_key`, `task_jump_prefix`, `ui::tasks`; `day_boundary_jumps_pan_and_reset_overlaps_without_changing_records`, `task_boundary_jumps_scroll_and_cancel_or_reset_the_g_prefix`, `boundary_bindings_handle_empty_tasks_and_remain_literal_in_forms` |
| w jumps to the next event's start; b first goes to the hovered block's start, then the previous event's start; retain overlaps, exact minutes and chronological navigation across dates and recurring skips | `move_event`, `move_to_event_start`; `event_jumps_visit_overlaps_and_other_weeks_in_both_directions`, `b_from_an_event_end_visits_its_start_before_the_previous_event`, `b_keeps_the_hovered_overlap_selected_for_start_stretching`, `b_returns_to_the_late_occurrence_start_then_skips_to_the_previous`; PTY uses e then b before stretching the start |
| e lands on the hovered block's last occupied cell, retains its selection for end stretching, and advances to the next block's end when repeated; handle exact minutes, overlaps, midnight, recurring occurrences and skips without editing records | `move_to_event_end`, `focus_occurrence_at`; `e_visits_block_ends_across_dates_preserving_exact_times_and_files`, `e_keeps_the_hovered_overlap_selected_and_space_stretches_its_end`, `e_is_safe_without_events_and_remains_literal_in_forms`, `e_uses_the_hovered_repeat_and_advances_past_skipped_occurrences`, `e_follows_late_recurring_blocks_without_changing_their_dates`; PTY uses e before end stretching and byte-exact undo |
| g uses a centered date form, optional current year, explicit years, containing Sunday week | `Form::go_to_date`, `Form::submit`, `focus_date`, `form_view`; `go_to_date_shows_containing_week_and_rejects_invalid_input`, `startup_and_date_jumps_keep_sunday_weeks_for_every_weekday` |
| Case-insensitive title search on either screen, Enter first match, n/N wrap, Escape clears | `search_matches`, `cycle_search`, `focus_path`, `handle`; `title_search_jumps_cycles_wraps_and_finds_overlapping_matches` |
| Automatic hover, overlap cycling without search, reset on movement, hovered event paints last, no extra lanes | `hovered_event`, `overlap_index`, `calendar`; `overlapping_and_partial_cell_events_are_reachable`, `event_jumps_visit_overlaps_and_other_weeks_in_both_directions` |
| Arbitrary minute times, 12-hour display, half-character edges, precise hovered times even with search/carrying; rendering never saves | `Time`, `paint_event`, `ui::draw`; `arbitrary_minutes_survive_form_storage_and_rendering`, `off_grid_edges_use_partial_slots_and_clip_at_the_view_edges`, `exact_hover_times_remain_visible_while_searching_or_carrying` |
| q explicitly quantizes to configured boundaries, ties later, one-slot minimum within day; undo exact originals | `quantize_event`, `handle`; `q_quantizes_only_the_selected_event_and_undo_restores_exact_minutes`, `quantize_respects_slot_size_short_events_and_midnight` |
| :w saves without exiting; ZZ saves and exits; ZQ / QQ exits without saving since the last save; Ctrl-C exits any interaction without saving; prefixes cancel/reset without intercepting form text | `Store::save`, `App::handle`, `run_command`; `zz_saves_all_pending_records_and_settings_before_exiting`, `w_saves_without_exiting_and_discard_quits_keep_only_the_last_save`, `qq_discards_deletions_and_undo_after_w_does_not_write`, `quit_prefixes_cancel_or_reset_and_are_literal_in_forms`, `failed_w_and_zz_keep_the_app_open_and_do_not_overwrite_external_edits`; PTY verifies real files before and after each save and quit path |
| a previews one cell without writes; h/l size earlier/later, reversing shrinks to the anchor then grows on the other side; cursor follows/pans, day bounds apply; a/Enter open details, Escape discards; title/date/start prefills, duration or end input | `Mode::Place`, `event_form`, `Form::event_span`, `Form::submit`; `tests/event_placement.rs` covers both directions, reversal, aliases, day bounds, off-grid anchors, month drill-down, save/undo/redo and linked allocation; input PTY creates backwards; `new_event_sizes_in_quarter_hours_before_writing`, `a_and_enter_finish_sizing_and_a_still_types_in_event_titles`, `invalid_forms_do_not_write_and_escape_discards` |
| All text prompts use Insert/Normal/Visual/Replace modes, grapheme-aware cursor edits, Vim motions/operators/counts, word/WORD/quote/nested-pair objects, f/F/t/T and ;/, searches, % matching, local undo/redo and system-clipboard p/P and yanks; Escape normal then cancel; Enter applies without saving; invalid input stays editable | `text_input::Editor`, `Form::input`, `handle_form`, `ui::text_input`; `tests/text_input.rs`, `tests/text_objects.rs`, `tests/clipboard.rs` (fresh external paste, yy/yiw/Visual export, shared prompts, Unicode/counts/undo, control sanitization, errors and persistence), `invalid_forms_do_not_write_and_escape_discards`, `invalid_and_cancelled_commands_leave_settings_unchanged`; `terminal_input_smoke.py` exercises modal event/task/command/search input and color validation/persistence in a PTY |
| Space stretches the boundary nearest the hovered cell center, tie/end for one-cell blocks; each h/l stages an edit and has its own undo; Space/Escape retain changes | `calendar_key`, `stretch`, `follow_boundary`; `stretch_uses_exact_cell_and_event_midpoints_for_every_slot_size`, `each_stretch_is_one_undo_and_escape_keeps_changes`, `space_exits_stretch_without_reverting`; PTY verifies pending edits, explicit saves and undo |
| m previews an entire move with h/j/k/l and week keys; m or Enter applies one undoable change; Escape cancels and restores cursor; preserve duration, arbitrary minutes, identity, links, prose and metadata; stop at day boundaries | `Mode::Move`, `recurrence::move_event`, `ui::calendar`; `move_preview_confirms_with_m_or_enter_preserves_records_and_undoes_once`, `move_cancel_noop_and_day_bounds_keep_exact_times`; recurrence PTY confirms both keys, exact undo and no disk writes before save |
| Repeating the mode key confirms direct manipulation; Enter also finishes stretching; text fields retain literal m/Space/a | `App::handle`; `repeating_mode_keys_confirm_manipulation_and_remain_literal_in_forms`, existing sizing regressions; both PTY scripts |
| Files and forms share readable daily/weekly/weekdays/monthly/yearly, intervals, selected weekdays, inclusive end dates and counts; serialize repeat/repeat_end as entered, accept legacy rrule and advanced RRULEs; validate patterns and skip dates | `friendly_rule`, `event_rule`, `Schedule::new`, `Form::submit`; `tests/readable_recurrence.rs` covers external files/CLI, input preservation, old headers, allocation, occurrence edits, save/history, no-repeat words and invalid/conflicting metadata; `friendly_repeat_inputs_create_rules_and_inclusive_end_dates`, `invalid_recurrence_never_saves_or_silently_becomes_a_oneoff`; recurrence PTY creates a series through the actual form |
| Store one file per series and generate concrete occurrences for rendering/hover/overlap/navigation/search; date filters omit invalid dates rather than clamp | `recurrence`, `App::occurrences`, `nearest_record`, `focus_occurrence`; `weekly_monthly_yearly_rules_expand_without_clamping_invalid_dates`, `navigation_search_and_rendering_follow_occurrences_across_weeks_and_skips`; recurrence PTY verifies one file through edits, skip, save and restart |
| d skips only the selected occurrence by original date; undo restores exact series bytes; series persists across restart | `App::handle`; `deleting_an_occurrence_updates_one_skip_and_undo_restores_exact_series`, `late_recurring_events_stay_on_their_written_day_and_delete_uses_original_date`; recurrence PTY verifies explicit save, skip undo, ZZ persistence and ZQ discard |
| m, Space and q edit only the hovered occurrence using source-date-keyed overrides; root date/times/rule stay intact even for the first occurrence; d removes its exception and skips its original date; o edits the series | `Event::span`, `set_span`, `move_event`, `stretch`, `follow_boundary`, `quantize_event`; `stretch_and_quantize_change_only_the_hovered_occurrence`, `moving_an_occurrence_keeps_the_root_rule_skips_and_end_unchanged`, `first_occurrence_edits_preserve_root_allocation_persistence_and_exact_undo`, `returning_an_occurrence_to_its_original_schedule_removes_the_exception`; PTY asserts root schedule equality across move/stretch/skip |
| Exceptions outside the original repeat window remain visible, navigable and persistent; colliding instances retain distinct identity; validate original dates, written times, COUNT membership and skip/override conflicts | `Schedule::new`, `occurrences`, `nearest`, occurrence source-date ordering; `exceptions_moved_outside_the_series_range_remain_visible_and_navigable`, `overlapping_instances_of_one_series_keep_distinct_identity_during_navigation_and_edits`, `invalid_exception_dates_times_and_skips_never_change_files`, `moving_a_late_event_previews_only_the_hovered_occurrence` |
| Cache occurrence windows and task allocation between redraws; invalidate on accepted edits, undo/redo, save or reload | `Store::revision`, `changed`, allocation cache; `App::occurrences`; `series_editor_reload_and_undo_refresh_views_and_allocation`, existing skip/stretch/move regressions |
| All events retain written clock times; recurring times never shift or skip because clocks change; legacy timezone metadata cannot block loading; new events/config omit it | `Schedule::visit`, `occurrences`, `Config::parse`; `recurrence_keeps_written_times_and_counts_across_clock_changes`, `tests/wall_clock.rs` cover old one-off/series/config files, CLI check, creation, editing, save/reload and exact undo |
| Finite recurring allocation sums every unskipped occurrence including past ones, substituting exception durations once; skips restore budget; indefinite linked series fully allocates its task | `Schedule::allocation`, `Store::allocated`; `linked_recurrences_count_each_occurrence_and_skips_restore_allocation`, `first_occurrence_edits_preserve_root_allocation_persistence_and_exact_undo`, existing task workflows |
| d deletes hovered events/tasks; u undoes and Ctrl-R redoes app/editor changes in the same session; new edits clear redo; both stay pending until save | `Store::delete`, `undo`, `redo`, `editor_finished`; `tests/redo.rs` covers history order, branching, settings, stretch, grouped deletion, allocation, conflicts, invalid drafts and text-input isolation; `carry_allocate_shorten_delete_and_undo`, `storage_roundtrip_preserves_prose_extras_and_exact_undo`, `invalid_editor_changes_can_be_undone`; PTY deletes/restores an event |
| o uses preferred editor on a temporary copy of the current buffer, releases terminal, reloads after return; quoted arguments; invalid edits stay pending with last valid view and undo available | `main::edit_file`, `Config::editor_command`, `Store::editor_finished`; `invalid_editor_changes_can_be_undone`; PTY executes a blocking editor, verifies the real record is unchanged until :w, resumes input and undoes its edit |
| : opens editable command line; editor command stages config, editor? queries, help lists, invalid commands stay open | `run_command`, `Store::set_editor`, `command_view`; `editor_commands_save_quoted_arguments_and_preserve_other_settings`, `invalid_and_cancelled_commands_leave_settings_unchanged`; PTY uses a pending editor setting and then saves it |
| Readable spreadsheet task screen, available height filled with uniform rows (two terminal lines, one on short terminals), thin rules, whole-row gray selection; only a leftover line below the grid; 50% title column, no title spill; scrolling survives resize | `ui::tasks`; `task_view_keeps_half_width_titles_and_selected_rows_visible`, `spreadsheet_shows_tasks_beyond_twelve_when_they_fit`, `spreadsheet_uses_available_height_with_breathing_room_and_scrolls_after_resize` in `tests/task_planning.rs` |
| t/Tab switch screens; work tasks have positive estimates; roots require deadlines, children inherit; roots/siblings sort earliest first | `Task::validate`, `TaskForest`, `Store::read_all`, `App::handle`; `t_toggles_task_view_and_uppercase_t_goes_to_today`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order`, `inherited_deadlines_follow_ancestors_and_explicit_dates_stay_fixed` |
| A opens week with a named remaining-time preview; h/j/k/l moves, Space toggles sizing, Enter/a places without a form, o optional details; cancellation changes no allocation | `Mode::Schedule`, `schedule_key`, `ui::calendar`; `named_task_preview_moves_resizes_places_remaining_time_and_undo_releases_allocation`, `preview_bounds_keep_full_duration_and_cancel_is_not_a_mutation`; general/subtasks/month PTY workflows |
| Unfinished work-task unblocked estimate minus all linked durations (past included), floor zero; shorten/delete returns allocation; manually edit links/estimates | `Store::allocated`, `Task::unblocked`; `carry_allocate_shorten_delete_and_undo`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order` |
| Nested groups aggregate each step once and sum individual unblocked budgets, preventing overallocation from consuming other steps' budgets; recurring occurrence edits update totals | `TaskForest::summaries`; `nested_totals_count_steps_once_and_do_not_transfer_overallocation`, `finite_recurrence_and_occurrence_edits_update_parent_totals` |
| Groups start closed, l/L toggles without moving selection, h collapses/goes to parent; a creates task/group, s adds child, gg/G targets visible rows, search reveals ancestors; scrolling/title bounds survive resize | `App::task_rows`, `task_key`, `focus_path`, `ui::tasks`; `create_nested_groups_and_steps_with_forms_then_carry_only_a_step`, `visible_tree_navigation_and_search_reveal_collapsed_ancestors`, `task_tree_rendering_scrolls_and_keeps_long_nested_titles_inside_the_title_column`; subtasks PTY |
| x retains completed steps and estimates with zero unblocked time; completed rows hidden by default, show-completed setting stages/saves/undoes; reopening restores budget without changing events | `Task::unblocked`, `TaskForest::summaries`, `Store::set_show_completed`; `completion_hides_finished_rows_keeps_estimates_and_blocks_and_is_undoable`, `completed_records_and_setting_follow_save_discard_and_exact_undo`; subtasks PTY |
| Stable parent links and friendly editor names/project paths handle duplicate titles; reparenting preserves task filenames, event links and exact undo | `Store::resolve_editor_parent`, `task_label`, `App::normalize`; `friendly_parent_editor_reparents_without_renaming_or_relinking_events`, `duplicate_group_names_use_project_paths_and_ambiguous_editor_changes_are_undoable` |
| Reject cycles, self-links, invalid parent paths, work-task parents and group event links; editor-only deletion rejects nonempty groups; missing parents remain visible; deleting last child preserves empty group and events | `Task::validate`, `TaskForest::new`, `Store::check_task_deletion`, `read_all`; `hierarchy_rejects_cycles_invalid_kinds_and_group_event_links_without_mutation`, `missing_parent_keeps_synced_children_visible_with_unknown_inherited_deadline`, `deleting_a_step_keeps_events_and_an_empty_group_and_undo_restores_its_budget` |
| d/D deletes a whole task subtree, including hidden completed descendants, in one undo; preserves every linked event/reference and restores allocation on undo; external child conflicts reject the whole change | `Store::delete`, `apply_changes`, `commit_with_validation`; `tests/task_planning.rs` covers byte-exact restoration before/after save, unsaved subgroup deletion, project totals and external conflicts; subtasks PTY deletes/restores a collapsed project |
| Markdown YAML facts and arbitrary prose, relative editable task links, UUID or hand-named files; unknown metadata/prose survives edits, exact formatting restored by undo | `Document::parse`, `encode`, `Event::validate`, `Stored<Task>::link`; `storage_roundtrip_preserves_prose_extras_and_exact_undo`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order` |
| New event and task files use their title, preserve readable Unicode, sanitize path/link delimiters and long names, and number duplicate saved/pending names without overwriting; later edits retain filenames and distinct task links | `Store::new_record_path`, `record_filename_stem`; `new_event_uses_its_title_and_keeps_its_filename_and_task_link_when_edited`, `title_filenames_reserve_saved_pending_and_deleted_names_and_never_clobber`, `title_filenames_preserve_unicode_and_sanitize_paths_and_long_titles`, `task_title_filenames_keep_duplicate_links_distinct_and_survive_title_edits`; both PTY checks assert event creation filenames, general PTY also asserts task filename |
| Editor copy shows task titles, accepts exact names for linking and relinking, blank unlinks; stable links survive title changes and restart; viewing adds no edits; duplicates and unknown names never silently change links | `Store::editor_text`, `resolve_editor_task`, `editor_finished`; `viewing_friendly_task_links_preserves_exact_bytes_and_undo_history`, `task_names_in_editor_relink_unlink_undo_and_survive_rename_and_restart`, `duplicate_and_unknown_task_names_never_silently_change_links`; PTY editor asserts the title is shown and the file reference is retained on save |
| Validate entire resulting data before accepting edits and before saving, same-directory staging and atomic replacement, no clobber on creation, retain permissions | `Store::commit_with_validation`, `save`, `read_all`, `atomic_write` (`persist_noclobber` for new files); `mutations_validate_the_entire_calendar_and_preserve_file_permissions` |
| Edits and undo check exact previous contents; failed reload preserves valid memory; reject nonregular Markdown records and symlinked record folders | `read_optional`, `read_folder`, `validate_folder`, `reload`; `refuses_to_overwrite_external_changes_on_edit_or_undo`, `mutations_validate_the_entire_calendar_and_preserve_file_permissions`, `symlinked_record_folders_are_rejected_at_startup_and_before_writes` |
| Single-writer, same-day source times with 24:00 end, no silent unsupported recurrence handling | `Event::validate`, `Time::try_from`, `Form::submit`; `invalid_forms_do_not_write_and_escape_discards`, `unsupported_recurrence_alias_is_rejected_without_changing_files`, `invalid_recurrence_never_saves_or_silently_becomes_a_oneoff`; limits documented in README and prototype |
| Usable executable, demo, file-only validation, help, persistence across restart, clean terminal lifecycle | `main.rs`, `demo.rs`, README; `cargo run --locked -- --demo --check`, CLI `--help`, release build, and `tests/terminal_smoke.py` |

## Reproducible checks

Task-view overhaul: `tests/task_planning.rs` adds startup/toggle, compact-row
capacity/resize, recursive deletion/one-step exact undo, save/restart, external
conflict, unsaved subtree totals, and named preview movement/resize/allocation
coverage. General, subtasks and month PTY flows use direct task placement; the
subtasks PTY also deletes and restores a collapsed project with one undo.
Formatting, Clippy with warnings denied, all **179 Rust tests**, all **five PTY
checks**, the debug build and demo `--check` passed for this update.

Uniform grid geometry: horizontal week height is rounded down to a multiple of
seven before any grid lines, event fills, titles or cursor cells are painted.
`tests/grid_geometry.rs` checks every terminal height from 20 through 80, all
seven day rows, event/cursor equality, and repeated grow/shrink redraws. It
asserts no fill or vertical rule remains below the grid: spare rows are a blank
margin, never extra height assigned to individual days. Existing geometry and
now-marker regressions use the same equal-row expectation.

Vertical-cut fills and grid clipping: `tests/tonal_blocks.rs` checks all ten
week event colors, constant tones down each column, flat narrow
blocks, fractional-edge preservation and unchanged files. It compares all cells
outside the grid before/after adding clipped/overlapping/Unicode events, at
44×20 through 136×38, deliberately leaving the viewport fitted to an older,
larger size. An offscreen placement/cursor regression guards the resize overflow.
Existing bounds/cursor/overlap tests check the intended column tones.
`examples/visual_check.rs` produces an SVG from the actual Ratatui buffer and
benchmarks a disposable dense week through Crossterm. The current local release
measurement was about 149 µs/frame and 384,379 bytes over 1,000 cursor moves;
idle redraw output remains 25 bytes. The earlier row-shaded experiment's timing
and output figures do not describe this version. These local measurements are
not portable performance guarantees or timing-sensitive test assertions.

Mode-shaped cursor fix: all **157 Rust tests**, formatting, Clippy with warnings
denied, debug build and all five PTY checks pass. `main::tests` verifies shape
selection without text; `tests/cursor.rs` checks native cursor visibility and
position for empty/deleted fields across all prompts and terminal sizes, plus
Visual highlighting without double inversion. The input PTY asserts actual
DECSCUSR block/beam/underline transitions and default restoration on cancel,
normal exit and Ctrl-C; the general PTY checks restoration after an external
editor changes the cursor shape.

Vim text-object expansion: all **154 Rust tests**, formatting, Clippy with
warnings denied, debug build and all five PTY checks pass. `tests/text_objects.rs`
covers word/WORD whitespace and punctuation, operator/object counts, nested
pairs, escaped quotes, empty and missing objects, Visual selection, local
undo/redo, character searches/repeats, pair matching and prompt isolation.
ASCII whitespace/count cases were cross-checked against Vim. The input PTY
uses `diw`, `ciw`, and `ci(` in actual forms and prompts.

Timezone removal: all **144 Rust tests**, formatting, Clippy with warnings denied,
debug build, and all **five PTY checks** pass. Existing timezone metadata no longer
blocks one-off events or config loading. New events omit it; recurrence uses
written dates/times without conversion. The default data directory also passes
read-only `--check` validation.

Interaction polish update: all **126 Rust tests** (including six new edge-case
regressions), formatting, Clippy with warnings denied, debug build and four
PTY checks pass. The new tests first reproduced five awkward interactions:
invalid move previews beyond midnight, clock-change move constraints (since
removed with timezone support), misaligned viewport panning for off-grid moves, lost overlap
selection after cancellation, and modal errors from stretching at boundaries.

Now/unsaved indicators update: formatting, Clippy with warnings denied, all
**120 Rust tests** (including 7 deterministic indicator regressions), debug
build, and all four PTY checks passed. Clock tests now inject local wall-clock readings rather
than sleeping or depending on the wall clock; midnight transitions,
15-minute rollover, clipping, resize, text/fill preservation and dirty-state
transitions are covered. Idle refresh is implemented by the one-second input
poll timeout, not by synthetic key events.

Open-day follow-up: `o` / `O` now opens the highlighted day from month view.
All **113 Rust tests** (including 10 calendar-view tests), Clippy with warnings
denied, formatting, debug build, and the month PTY check passed. Month Shift-J
is explicitly tested with both uppercase and lowercase-plus-SHIFT key reports.

Month-view update: formatting, Clippy with warnings denied, all **112 Rust tests**
(65 general, 24 move/recurrence, 13 subtasks, 9 calendar-view regressions and one
model test), debug build, and all **four PTY checks** passed. The shared PTY
resize helper now drains redraw output before the next input; the recurrence
check previously raced successive resizes and quit. This update did not rerun
the release build; the release verification below is historical.

Checked on 2026-10-12: formatting, Clippy with warnings denied, all 101 Rust
tests (63 general workflows, 24 move/recurrence workflows, 13 subtask workflows,
one model test), all three PTY checks, the optimized
release build, and release demo validation all passed. The demo validated five
events and four task/group records. Release CLI help lists `:w`, `ZZ`, and `ZQ`.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/terminal_smoke.py
python tests/terminal_recurrence_smoke.py
python tests/terminal_subtasks_smoke.py
python tests/terminal_month_smoke.py
python tests/terminal_input_smoke.py
cargo build --release --locked
./target/release/callen --demo --check
```

The PTY check uses temporary files and drives the real executable. It verifies
creation, allocation, pending settings, stretching, byte-exact undo, external
editor handoff, narrow/small/large terminal resizes, search, deletion, persistence,
`:w`, `ZZ`, `ZQ` / `QQ`, Ctrl-C from help, alternate-screen exit and restoration of canonical
terminal input. Buffer tests establish exact grid, fill and text geometry;
physical rendering of independently colored underlines requires SGR 58 support
in the user's terminal, as documented in the README.

The recurrence PTY check creates a weekly series with an occurrence count using
the real form, moves a later occurrence with both m and Enter, skips it, stretches
that occurrence and undoes all three operations byte-exactly. It verifies the
unchanged root date/times/rule, source-date exception identity, pending
changes, one series file, resize, restart, ZZ, :w and ZQ.

The month PTY check exercises uppercase M/W/J/K, month paging and clamping,
week drill-down, date-only selection safety, one-week move preview and exact
undo, task carrying through month view, minimum/large resizes and save/discard.
