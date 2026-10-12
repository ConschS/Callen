# Prototype verification

The implementation follows the implemented slice and provisional decisions in
[prototype.md](prototype.md), using [vision.md](vision.md) for the interaction
and visual requirements. Whole-event movement and recurring series are now part
of the implemented slice, following the user's explicit request. Remaining
deferrals include direct overnight inputs, subdaily/multiple-time recurrence,
additional views, automatic watching, persistent undo/redo and independent
deadline records. Invalid or unsupported recurrence metadata is rejected rather
than silently treated as a one-off event.

The executable is Rust with Ratatui. It runs against user-owned Markdown files
without a server or account. Both a disposable demo and a persistent data
directory are available. The walkthrough and key reference are in the README.

## Requirements and evidence

The named regressions below live in [tests/workflows.rs](../tests/workflows.rs)
and [tests/move_and_recurrence.rs](../tests/move_and_recurrence.rs).
The implementation references establish behavior beyond individual examples.
Saving now follows the user's explicit update: `:w` saves, `ZZ` saves and exits,
and `ZQ` / `QQ` exits without saving. This supersedes the initial immediate-write behavior.

| Requirement | Current evidence |
| --- | --- |
| One Sunday–Saturday week, days vertical, time horizontal; resize uses height without extra weeks or wider cells | `CalendarGrid` and `calendar` in `src/ui.rs`; `calendar_stays_one_week_and_uses_terminal_height_after_resizing`, `startup_and_date_jumps_keep_sunday_weeks_for_every_weekday` |
| Default 7am–10pm, configurable 15/30/60 minute cells, narrow-terminal panning and cursor visibility | `Config::default`, `Config::validate`, `App::fit_width`, `reveal_cursor`; `navigation_pans_time_and_crosses_weeks`, `cursor_fills_whole_cell_after_movement_pan_and_resize` |
| Terminal background and text, minimal default calendar, supporting UI only during interactions | `ui::draw`, unmodified default Ratatui styles; `empty_ui_uses_terminal_colours_and_no_font_emphasis` |
| Continuous thin rules with brighter hours, dim quarters, preserved brightness at crossings | `CalendarGrid::vertical_style`, `draw_edge`, `draw_day_lines`; `grid_crossings_preserve_distinct_hour_and_quarter_hour_brightness` |
| Event fills and subdued cursor occupy the same cell bounds; preserve titles, neighboring fills and day rules | `paint_event`, `paint_fill`; `events_fill_their_cells_without_padding_or_reversed_colors`, `cursor_preserves_the_event_title_and_neighboring_backgrounds`, `event_and_cursor_fill_the_same_cells_without_covering_day_rules`, `overlapping_events_do_not_clear_neighboring_backgrounds` |
| Titles inside Gruvbox blocks, random persisted color without category meaning | `Form::submit` assigns a random UUID byte modulo eight; `Event.color` is serialized; `ui::COLORS` and `calendar` render titles and fills |
| Titles wrap across each box's width and height, center vertically, split long words, and mark overflow with an ellipsis while keeping Unicode clusters intact | `event_title`, `wrap_event_title`; `event_titles_wrap_and_center_with_resize_without_changing_cursor_or_grid_bounds`, `narrow_event_titles_keep_unicode_clusters_and_mark_only_overflow`; existing partial-edge and overlap regressions remain passing |
| Vim/arrows navigate empty cells and events; weeks pan when leaving their range; T goes to today | `App::calendar_key`, `move_time`, `move_date`, `move_week`; `navigation_pans_time_and_crosses_weeks`, `t_toggles_task_view_and_uppercase_t_goes_to_today`, `navigation_stops_safely_at_the_supported_date_limits` |
| Calendar 0/$ jump to the first/last time cell on the same day, pan into view and reset overlap cycling; tasks gg/G jump to the first/last row and keep it visible; pending g cancels on Escape or another action; calendar g and literal form text remain intact | `calendar_key`, `task_key`, `task_jump_prefix`, `ui::tasks`; `day_boundary_jumps_pan_and_reset_overlaps_without_changing_records`, `task_boundary_jumps_scroll_and_cancel_or_reset_the_g_prefix`, `boundary_bindings_handle_empty_tasks_and_remain_literal_in_forms` |
| w/b traverse events chronologically, across dates and overlaps, stopping at the ends | `move_event`, chronological store sorting; `event_jumps_visit_overlaps_and_other_weeks_in_both_directions` |
| e lands on the hovered block's last occupied cell, retains its selection for end stretching, and advances to the next block's end when repeated; handle exact minutes, overlaps, midnight, recurring occurrences and skips without editing records | `move_to_event_end`, `occurrence_end`, `focus_occurrence_at`; `e_visits_block_ends_across_dates_preserving_exact_times_and_files`, `e_keeps_the_hovered_overlap_selected_and_space_stretches_its_end`, `e_is_safe_without_events_and_remains_literal_in_forms`, `e_uses_the_hovered_repeat_and_advances_past_skipped_occurrences`, `e_follows_the_whole_converted_block_through_midnight`; PTY uses e before end stretching and byte-exact undo |
| g uses a centered date form, optional current year, explicit years, containing Sunday week | `Form::go_to_date`, `Form::submit`, `focus_date`, `form_view`; `go_to_date_shows_containing_week_and_rejects_invalid_input`, `startup_and_date_jumps_keep_sunday_weeks_for_every_weekday` |
| Case-insensitive title search on either screen, Enter first match, n/N wrap, Escape clears | `search_matches`, `cycle_search`, `focus_path`, `handle`; `title_search_jumps_cycles_wraps_and_finds_overlapping_matches` |
| Automatic hover, overlap cycling without search, reset on movement, hovered event paints last, no extra lanes | `hovered_event`, `overlap_index`, `calendar`; `overlapping_and_partial_cell_events_are_reachable`, `event_jumps_visit_overlaps_and_other_weeks_in_both_directions` |
| Arbitrary minute times, 12-hour display, half-character edges, precise hovered times even with search/carrying; rendering never saves | `Time`, `paint_event`, `ui::draw`; `arbitrary_minutes_survive_form_storage_and_rendering`, `off_grid_edges_use_partial_slots_and_clip_at_the_view_edges`, `exact_hover_times_remain_visible_while_searching_or_carrying` |
| q explicitly quantizes to configured boundaries, ties later, one-slot minimum within day; undo exact originals | `quantize_event`, `handle`; `q_quantizes_only_the_selected_event_and_undo_restores_exact_minutes`, `quantize_respects_slot_size_short_events_and_midnight` |
| :w saves without exiting; ZZ saves and exits; ZQ / QQ exits without saving since the last save; Ctrl-C exits any interaction without saving; prefixes cancel/reset without intercepting form text | `Store::save`, `App::handle`, `run_command`; `zz_saves_all_pending_records_and_settings_before_exiting`, `w_saves_without_exiting_and_discard_quits_keep_only_the_last_save`, `qq_discards_deletions_and_undo_after_w_does_not_write`, `quit_prefixes_cancel_or_reset_and_are_literal_in_forms`, `failed_w_and_zz_keep_the_app_open_and_do_not_overwrite_external_edits`; PTY verifies real files before and after each save and quit path |
| a previews one cell without writes, h/l size, a/Enter open details, Escape discards; title/date/start prefills, duration or end input | `Mode::Place`, `event_form`, `Form::event_span`, `Form::submit`; `new_event_sizes_in_quarter_hours_before_writing`, `a_and_enter_finish_sizing_and_a_still_types_in_event_titles`, `invalid_forms_do_not_write_and_escape_discards` |
| Forms support Tab/Shift-Tab, appended text, Backspace, Ctrl-U, Enter save, Escape discard; invalid input stays editable | `Form::input`, `handle_form`, `form_view`; `invalid_forms_do_not_write_and_escape_discards`, `invalid_and_cancelled_commands_leave_settings_unchanged`; PTY types forms and clears fields |
| Space stretches the boundary nearest the hovered cell center, tie/end for one-cell blocks; each h/l stages an edit and has its own undo; Space/Escape retain changes | `calendar_key`, `stretch`, `follow_boundary`; `stretch_uses_exact_cell_and_event_midpoints_for_every_slot_size`, `each_stretch_is_one_undo_and_escape_keeps_changes`, `space_exits_stretch_without_reverting`; PTY verifies pending edits, explicit saves and undo |
| m previews an entire move with h/j/k/l and week keys; m or Enter applies one undoable change; Escape cancels and restores cursor; preserve duration, arbitrary minutes, identity, links, prose and metadata; stop at day boundaries | `Mode::Move`, `recurrence::move_event`, `ui::calendar`; `move_preview_confirms_with_m_or_enter_preserves_records_and_undoes_once`, `move_cancel_noop_and_day_bounds_keep_exact_times`; recurrence PTY confirms both keys, exact undo and no disk writes before save |
| Repeating the mode key confirms direct manipulation; Enter also finishes stretching; text fields retain literal m/Space/a | `App::handle`; `repeating_mode_keys_confirm_manipulation_and_remain_literal_in_forms`, existing sizing regressions; both PTY scripts |
| Friendly repeat creation supports daily/weekly/weekdays/monthly/yearly, intervals, selected weekdays, inclusive end dates and counts; validate RRULE, explicit IANA zone and skip dates | `friendly_rule`, `Schedule::new`, `Form::submit`; `friendly_repeat_inputs_create_rules_and_inclusive_end_dates`, `invalid_recurrence_never_saves_or_silently_becomes_a_oneoff`; recurrence PTY creates a series through the actual form |
| Store one file per series and generate concrete occurrences for rendering/hover/overlap/navigation/search; date filters omit invalid dates rather than clamp | `recurrence`, `App::occurrences`, `nearest_record`, `focus_occurrence`; `weekly_monthly_yearly_rules_expand_without_clamping_invalid_dates`, `navigation_search_and_rendering_follow_occurrences_across_weeks_and_skips`; recurrence PTY verifies one file through edits, skip, save and restart |
| d skips only the selected occurrence in source-zone skips; undo restores exact series bytes; series persists across restart | `App::handle`; `deleting_an_occurrence_updates_one_skip_and_undo_restores_exact_series`, `timezone_conversion_splits_midnight_and_delete_uses_source_date`; recurrence PTY verifies explicit save, skip undo, ZZ persistence and ZQ discard |
| Stretch, quantize, move and editor changes affect series; no single-occurrence overrides; moving adjusts weekdays, repeat end and skips; keep focus on later occurrence | `stretch`, `follow_boundary`, `quantize_event`, `move_event`, editor handoff; `stretch_and_quantize_on_later_occurrences_change_the_series_without_jumping_to_anchor`, `moving_a_weekly_series_shifts_weekdays_skips_and_end_without_instance_overrides`, `series_editor_reload_undo_and_display_zone_changes_refresh_views_and_allocation`; bold README guidance and help specify series-wide behavior |
| Cache occurrence windows and task allocation between redraws; invalidate on accepted edits, undo, save, reload or display zone changes | `Store::revision`, `changed`, allocation cache; `App::occurrences`; `series_editor_reload_undo_and_display_zone_changes_refresh_views_and_allocation`, existing skip/stretch/move regressions |
| Source-zone local times recur across DST, display-zone conversion can split midnight, invalid starts do not consume COUNT | `Schedule::visit`, `occurrences`, explicit zone in config/form/files; `timezones_preserve_local_starts_across_dst_and_invalid_starts_do_not_consume_count`, `timezone_conversion_splits_midnight_and_delete_uses_source_date` |
| Finite recurring allocation sums every unskipped occurrence including past ones; skips restore budget; indefinite linked series fully allocates its task | `Schedule::allocation`, `Store::allocated`; `linked_recurrences_count_each_occurrence_and_skips_restore_allocation`, existing task workflows |
| d deletes hovered events/tasks; u undoes app and editor changes in the same session | `Store::delete`, `undo`, `editor_finished`; `carry_allocate_shorten_delete_and_undo`, `storage_roundtrip_preserves_prose_extras_and_exact_undo`, `invalid_editor_changes_can_be_undone`; PTY deletes/restores an event |
| o uses preferred editor on a temporary copy of the current buffer, releases terminal, reloads after return; quoted arguments; invalid edits stay pending with last valid view and undo available | `main::edit_file`, `Config::editor_command`, `Store::editor_finished`; `invalid_editor_changes_can_be_undone`; PTY executes a blocking editor, verifies the real record is unchanged until :w, resumes input and undoes its edit |
| : opens editable command line; editor command stages config, editor? queries, help lists, invalid commands stay open | `run_command`, `Store::set_editor`, `command_view`; `editor_commands_save_quoted_arguments_and_preserve_other_settings`, `invalid_and_cancelled_commands_leave_settings_unchanged`; PTY uses a pending editor setting and then saves it |
| Separate seven-row task screen, thin rules, gray selection fills through the bottom rule without spilling into neighboring rows; 50% title column, other fields share rest, no title spill; scrolling keeps selected task visible | `tasks`; `task_view_keeps_half_width_titles_and_selected_rows_visible` checks every selected row across three terminal sizes and scrolling, `renders_all_screens_at_small_and_large_terminal_sizes` |
| t/Tab switch screens; tasks require deadline and positive minute estimate, sort earliest first, deletion is completion | `Task::validate`, `Store::read_all`, `App::handle`; `t_toggles_task_view_and_uppercase_t_goes_to_today`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order`, `deleting_tasks_keeps_all_linked_event_files` |
| A carries selected task with indication; a creates one linked event with prefilled title; success ends carrying, cancelled form retains it, Escape cancels | `task_key`, `event_form`, `submit_form`, `ui::draw`; `carry_allocate_shorten_delete_and_undo`, `carrying_survives_cancelled_form_until_escape`; PTY carries/allocates a task |
| Unblocked estimate minus all linked durations (past included), floor zero; shorten/delete returns allocation; manually edit links/estimates; no completion flag | `Store::allocated`, `Task::unblocked`; `carry_allocate_shorten_delete_and_undo`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order` |
| Deleting tasks preserves every linked event and its reference, including future events; absent task links are inert; undo restores allocation | `delete` touches one path, optional links do not require target existence; `deleting_tasks_keeps_all_linked_event_files` |
| Markdown YAML facts and arbitrary prose, relative editable task links, UUID or hand-named files; unknown metadata/prose survives edits, exact formatting restored by undo | `Document::parse`, `encode`, `Event::validate`, `Stored<Task>::link`; `storage_roundtrip_preserves_prose_extras_and_exact_undo`, `editing_task_links_estimates_and_deadlines_recalculates_allocation_and_order` |
| New event and task files use their title, preserve readable Unicode, sanitize path/link delimiters and long names, and number duplicate saved/pending names without overwriting; later edits retain filenames and distinct task links | `Store::new_record_path`, `record_filename_stem`; `new_event_uses_its_title_and_keeps_its_filename_and_task_link_when_edited`, `title_filenames_reserve_saved_pending_and_deleted_names_and_never_clobber`, `title_filenames_preserve_unicode_and_sanitize_paths_and_long_titles`, `task_title_filenames_keep_duplicate_links_distinct_and_survive_title_edits`; both PTY checks assert event creation filenames, general PTY also asserts task filename |
| Editor copy shows task titles, accepts exact names for linking and relinking, blank unlinks; stable links survive title changes and restart; viewing adds no edits; duplicates and unknown names never silently change links | `Store::editor_text`, `resolve_editor_task`, `editor_finished`; `viewing_friendly_task_links_preserves_exact_bytes_and_undo_history`, `task_names_in_editor_relink_unlink_undo_and_survive_rename_and_restart`, `duplicate_and_unknown_task_names_never_silently_change_links`; PTY editor asserts the title is shown and the file reference is retained on save |
| Validate entire resulting data before accepting edits and before saving, same-directory staging and atomic replacement, no clobber on creation, retain permissions | `Store::commit`, `save`, `read_all`, `atomic_write` (`persist_noclobber` for new files); `mutations_validate_the_entire_calendar_and_preserve_file_permissions` |
| Edits and undo check exact previous contents; failed reload preserves valid memory; reject nonregular Markdown records and symlinked record folders | `read_optional`, `read_folder`, `validate_folder`, `reload`; `refuses_to_overwrite_external_changes_on_edit_or_undo`, `mutations_validate_the_entire_calendar_and_preserve_file_permissions`, `symlinked_record_folders_are_rejected_at_startup_and_before_writes` |
| Single-writer, same-day source times with 24:00 end, no silent unsupported recurrence handling | `Event::validate`, `Time::try_from`, `Form::submit`; `invalid_forms_do_not_write_and_escape_discards`, `incomplete_recurrence_is_rejected_without_changing_files`, `invalid_recurrence_never_saves_or_silently_becomes_a_oneoff`; limits documented in README and prototype |
| Usable executable, demo, file-only validation, help, persistence across restart, clean terminal lifecycle | `main.rs`, `demo.rs`, README; `cargo run --locked -- --demo --check`, CLI `--help`, release build, and `tests/terminal_smoke.py` |

## Reproducible checks

Checked on 2026-10-12: formatting, Clippy with warnings denied, all 79 Rust
tests (61 general workflows, 17 move/recurrence workflows, one model test), both PTY checks, the optimized
release build, and release demo validation all passed. The demo validated five
events and three tasks. Release CLI help lists `:w`, `ZZ`, and `ZQ`.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/terminal_smoke.py
python tests/terminal_recurrence_smoke.py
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
the real form, moves a later occurrence's entire series with both m and Enter,
skips one date, stretches the series and undoes all three operations byte-exactly.
It verifies pending changes, one series file, resize, restart, ZZ, :w and ZQ.
