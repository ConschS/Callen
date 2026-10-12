use std::fs;

use callen::{
    app::{App, Effect, Mode},
    config::Config,
    form::{Form, Submission},
    model::{Event, Task, Time},
    recurrence::{self, Schedule},
    storage::{Document, Store},
    ui,
};
use chrono::{Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend, style::Color};

fn date() -> NaiveDate {
    day("2026-09-21")
}
fn day(input: &str) -> NaiveDate {
    input.parse().unwrap()
}
fn press(app: &mut App, key: KeyCode) {
    app.handle(KeyEvent::new(key, KeyModifiers::NONE)).unwrap();
}
fn key(app: &mut App, c: char) {
    press(app, KeyCode::Char(c));
}
fn app() -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(dir.path().to_owned()).unwrap();
    let config = Config {
        timezone: "UTC".into(),
        ..Config::default()
    };
    (dir, App::new(store, config, date()))
}
fn event(start: u16, end: u16) -> Document<Event> {
    Document {
        facts: Event {
            title: "Work".into(),
            date: date(),
            start: Time(start),
            end: Time(end),
            task: None,
            color: 2,
            rrule: None,
            timezone: None,
            skips: vec![],
            extra: Default::default(),
        },
        body: "\nKeep **these notes**.\n".into(),
    }
}
fn series(rule: &str) -> Document<Event> {
    let mut doc = event(420, 480);
    doc.facts.rrule = Some(rule.into());
    doc.facts.timezone = Some("UTC".into());
    doc
}
fn occurrences(event: &Event, from: &str, to: &str, zone: &str) -> Vec<recurrence::Occurrence> {
    recurrence::occurrences(event, day(from), day(to), zone.parse().unwrap()).unwrap()
}

#[test]
fn move_preview_confirms_with_m_or_enter_preserves_records_and_undoes_once() {
    for confirm in [KeyCode::Char('m'), KeyCode::Enter] {
        let (_dir, mut app) = app();
        app.store
            .create_task(Document {
                facts: Task {
                    title: "Proposal".into(),
                    deadline: date(),
                    minutes: 120,
                    extra: Default::default(),
                },
                body: String::new(),
            })
            .unwrap();
        let mut doc = event(422, 497);
        doc.facts.task = Some(app.store.tasks[0].link());
        doc.facts.extra.insert("owner".into(), "Me".into());
        app.store.create_event(doc.clone()).unwrap();
        app.store.save().unwrap();
        app.store.clear_history();
        let path = app.store.events[0].path.clone();
        let original = app.store.raw(&path).unwrap();
        app.time = Time(435);
        key(&mut app, 'm');
        assert!(matches!(app.mode, Mode::Move { .. }));
        assert_eq!(app.time, Time(422));
        for c in ['l', 'j', ']', 'h'] {
            key(&mut app, c);
        }
        assert_eq!((app.date, app.time), (date() + Days::new(8), Time(422)));
        assert_eq!(app.store.raw(&path).unwrap(), original);
        let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
        app.fit_width(100);
        terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
        assert_eq!(
            app.store.raw(&path).unwrap(),
            original,
            "preview rendering must not edit"
        );
        press(&mut app, confirm);
        assert!(matches!(app.mode, Mode::Browse));
        let moved = &app.store.events[0];
        assert_eq!(moved.path, path);
        assert_eq!(moved.facts().date, date() + Days::new(8));
        assert_eq!(
            (moved.facts().start, moved.facts().end),
            (Time(422), Time(497))
        );
        assert_eq!(moved.facts().task, doc.facts.task);
        assert_eq!(moved.facts().extra, doc.facts.extra);
        assert_eq!(moved.document.body, doc.body);
        assert_eq!(app.store.allocated(&app.store.tasks[0]), 75);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        app.store.save().unwrap();
        assert_ne!(fs::read_to_string(&path).unwrap(), original);
        key(&mut app, 'u');
        assert_eq!(app.store.raw(&path).unwrap(), original);
        assert!(!app.store.undo().unwrap());
        app.store.save().unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }
}

#[test]
fn move_cancel_noop_and_day_bounds_keep_exact_times() {
    let (_dir, mut app) = app();
    key(&mut app, 'm');
    assert!(matches!(app.mode, Mode::Browse));
    app.store.create_event(event(422, 487)).unwrap();
    app.store.clear_history();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    app.time = Time(435);
    for finish in [KeyCode::Char('m'), KeyCode::Enter] {
        key(&mut app, 'm');
        press(&mut app, finish);
        assert_eq!(app.store.raw(&path).unwrap(), original);
        assert!(!app.store.undo().unwrap());
    }
    app.time = Time(435);
    key(&mut app, 'm');
    for c in ['l', 'j', ']'] {
        key(&mut app, c);
    }
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.date, app.time), (date(), Time(435)));
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(!app.store.undo().unwrap());
    key(&mut app, 'm');
    for _ in 0..100 {
        key(&mut app, 'l');
    }
    assert_eq!(app.time, Time(1375));
    for _ in 0..100 {
        key(&mut app, 'h');
    }
    assert_eq!(app.time, Time(0));
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.store.raw(&path).unwrap(), original);
}

#[test]
fn repeating_mode_keys_confirm_manipulation_and_remain_literal_in_forms() {
    let (_dir, mut app) = app();
    app.store.create_event(event(420, 480)).unwrap();
    for finish in [KeyCode::Char(' '), KeyCode::Enter] {
        key(&mut app, ' ');
        key(&mut app, 'h');
        press(&mut app, finish);
        assert!(matches!(app.mode, Mode::Browse));
        key(&mut app, 'u');
    }
    app.mode = Mode::Form(Form::event(date(), Time(600), None));
    for c in ['m', ' ', 'a'] {
        key(&mut app, c);
    }
    assert!(matches!(&app.mode, Mode::Form(form) if form.fields[0].value == "m a"));
}

#[test]
fn friendly_repeat_inputs_create_rules_and_inclusive_end_dates() {
    for (input, ending, expected) in [
        ("daily", "3 times", "FREQ=DAILY;INTERVAL=1;COUNT=3"),
        (
            "weekly on mon,wed,fri",
            "",
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,WE,FR",
        ),
        ("weekdays", "", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"),
        ("every 2 weeks", "", "FREQ=WEEKLY;INTERVAL=2"),
        ("monthly", "", "FREQ=MONTHLY;INTERVAL=1"),
        ("yearly", "", "FREQ=YEARLY;INTERVAL=1"),
    ] {
        let mut form = Form::event(date(), Time(420), None);
        form.fields[0].value = "Routine".into();
        form.fields[5].value = input.into();
        form.fields[6].value = ending.into();
        form.fields[7].value = "UTC".into();
        let Submission::Event(doc) = form.submit().unwrap() else {
            panic!()
        };
        assert_eq!(doc.facts.rrule.as_deref(), Some(expected));
        assert_eq!(doc.facts.timezone.as_deref(), Some("UTC"));
    }
    let rule = recurrence::friendly_rule("daily", "2026-09-23", date(), "America/Vancouver")
        .unwrap()
        .unwrap();
    assert!(rule.ends_with("UNTIL=20260924T065959Z"));
    let mut doc = series(&rule);
    doc.facts.timezone = Some("America/Vancouver".into());
    let dates = occurrences(&doc.facts, "2026-09-21", "2026-09-25", "America/Vancouver");
    assert_eq!(
        dates.iter().map(|occ| occ.date).collect::<Vec<_>>(),
        vec![date(), date() + Days::new(1), date() + Days::new(2)]
    );
}

#[test]
fn weekly_monthly_yearly_rules_expand_without_clamping_invalid_dates() {
    let doc = series("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE,FR;COUNT=6");
    let actual = occurrences(&doc.facts, "2026-09-21", "2026-10-10", "UTC");
    let expected = [
        "2026-09-21",
        "2026-09-23",
        "2026-09-25",
        "2026-10-05",
        "2026-10-07",
        "2026-10-09",
    ];
    assert_eq!(
        actual.iter().map(|occ| occ.date).collect::<Vec<_>>(),
        expected.map(day)
    );
    let mut doc = series("FREQ=MONTHLY;COUNT=3");
    doc.facts.date = day("2026-01-31");
    assert_eq!(
        occurrences(&doc.facts, "2026-01-01", "2026-06-01", "UTC")
            .iter()
            .map(|occ| occ.date)
            .collect::<Vec<_>>(),
        ["2026-01-31", "2026-03-31", "2026-05-31"].map(day)
    );
    doc.facts.date = day("2024-02-29");
    doc.facts.rrule = Some("FREQ=YEARLY;COUNT=3".into());
    assert_eq!(
        occurrences(&doc.facts, "2024-01-01", "2033-01-01", "UTC")
            .iter()
            .map(|occ| occ.date)
            .collect::<Vec<_>>(),
        ["2024-02-29", "2028-02-29", "2032-02-29"].map(day)
    );
    doc.facts.date = day("2026-09-14");
    doc.facts.rrule = Some("FREQ=MONTHLY;BYDAY=2MO;COUNT=3".into());
    assert_eq!(
        occurrences(&doc.facts, "2026-09-01", "2026-12-01", "UTC")
            .iter()
            .map(|occ| occ.date)
            .collect::<Vec<_>>(),
        ["2026-09-14", "2026-10-12", "2026-11-09"].map(day)
    );
}

#[test]
fn timezones_preserve_local_starts_across_dst_and_invalid_starts_do_not_consume_count() {
    let mut doc = series("FREQ=DAILY;COUNT=3");
    doc.facts.date = day("2026-10-31");
    doc.facts.start = Time(540);
    doc.facts.end = Time(600);
    doc.facts.timezone = Some("America/Vancouver".into());
    let local = occurrences(&doc.facts, "2026-10-31", "2026-11-03", "America/Vancouver");
    assert!(
        local
            .iter()
            .all(|occ| occ.start == Time(540) && occ.end == Time(600))
    );
    let utc = occurrences(&doc.facts, "2026-10-31", "2026-11-03", "UTC");
    assert_eq!(
        utc.iter().map(|occ| occ.start).collect::<Vec<_>>(),
        vec![Time(960), Time(1020), Time(1020)]
    );
    doc.facts.date = day("2026-03-01");
    doc.facts.start = Time(150);
    doc.facts.end = Time(210);
    doc.facts.rrule = Some("FREQ=WEEKLY;COUNT=3".into());
    let actual = occurrences(&doc.facts, "2026-03-01", "2026-03-30", "America/Vancouver");
    assert_eq!(
        actual.iter().map(|occ| occ.date).collect::<Vec<_>>(),
        ["2026-03-01", "2026-03-15", "2026-03-22"].map(day)
    );
    assert!(actual.iter().all(|occ| occ.start == Time(150)));
    doc.facts.date = day("2026-03-08");
    assert!(
        doc.facts.validate().is_err(),
        "a nonexistent first start must fail clearly"
    );
}

#[test]
fn deleting_an_occurrence_updates_one_skip_and_undo_restores_exact_series() {
    let (dir, mut app) = app();
    app.store
        .create_event(series("FREQ=WEEKLY;COUNT=4"))
        .unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    for _ in 0..2 {
        key(&mut app, ']');
    }
    assert_eq!(app.date, day("2026-10-05"));
    assert!(app.hovered_event().is_some());
    key(&mut app, 'd');
    assert_eq!(app.store.events.len(), 1);
    assert_eq!(app.store.events[0].facts().skips, vec![day("2026-10-05")]);
    assert!(app.hovered_event().is_none());
    assert_eq!(app.occurrences(date(), day("2026-10-20")).unwrap().len(), 3);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    key(&mut app, 'u');
    assert_eq!(app.store.raw(&path).unwrap(), original);
    assert!(app.hovered_event().is_some());
    key(&mut app, 'd');
    app.store.save().unwrap();
    let reopened = Store::open(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.events.len(), 1);
    assert_eq!(reopened.events[0].facts().skips, vec![day("2026-10-05")]);
    assert_eq!(fs::read_dir(dir.path().join("events")).unwrap().count(), 1);
}

#[test]
fn stretch_and_quantize_on_later_occurrences_change_the_series_without_jumping_to_anchor() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=WEEKLY;COUNT=4");
    doc.facts.start = Time(422);
    doc.facts.end = Time(487);
    app.store.create_event(doc).unwrap();
    key(&mut app, ']');
    let later = app.date;
    key(&mut app, ' ');
    key(&mut app, 'h');
    assert_eq!(app.date, later);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Browse));
    let all = app.occurrences(date(), day("2026-10-20")).unwrap();
    assert!(all.iter().all(|event| event.occurrence.start == Time(407)));
    key(&mut app, 'u');
    app.time = Time(435);
    key(&mut app, 'q');
    assert_eq!(app.date, later);
    assert!(
        app.occurrences(date(), day("2026-10-20"))
            .unwrap()
            .iter()
            .all(|event| event.occurrence.start == Time(420) && event.occurrence.end == Time(480))
    );
    key(&mut app, 'u');
    assert_eq!(
        (
            app.store.events[0].facts().start,
            app.store.events[0].facts().end
        ),
        (Time(422), Time(487))
    );
}

#[test]
fn navigation_search_and_rendering_follow_occurrences_across_weeks_and_skips() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=WEEKLY;COUNT=4");
    doc.facts.skips.push(day("2026-09-28"));
    app.store.create_event(doc).unwrap();
    key(&mut app, 'w');
    assert_eq!(app.date, day("2026-10-05"));
    let mut terminal = Terminal::new(TestBackend::new(100, 28)).unwrap();
    app.fit_width(100);
    terminal.draw(|frame| ui::draw(frame, &app)).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
    assert!(text.contains("Work"));
    assert!(
        buffer
            .content
            .iter()
            .any(|cell| cell.bg == Color::Rgb(152, 151, 26))
    );
    key(&mut app, 'w');
    assert_eq!(app.date, day("2026-10-12"));
    key(&mut app, 'w');
    assert_eq!(app.date, day("2026-10-12"));
    key(&mut app, 'b');
    assert_eq!(app.date, day("2026-10-05"));
    key(&mut app, '/');
    for c in "Work".chars() {
        key(&mut app, c);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.date, day("2026-10-05"));
    assert!(app.hovered_event().is_some());
}

#[test]
fn moving_a_weekly_series_shifts_weekdays_skips_and_end_without_instance_overrides() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE;UNTIL=20261007T235959Z");
    doc.facts.skips.push(day("2026-09-23"));
    app.store.create_event(doc).unwrap();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    key(&mut app, 'w');
    assert_eq!(app.date, day("2026-10-05"));
    key(&mut app, 'm');
    key(&mut app, 'j');
    key(&mut app, 'l');
    key(&mut app, 'm');
    assert_eq!((app.date, app.time), (day("2026-10-06"), Time(435)));
    assert_eq!(app.store.events.len(), 1);
    assert_eq!(app.store.events[0].facts().date, day("2026-09-22"));
    assert_eq!(app.store.events[0].facts().skips, vec![day("2026-09-24")]);
    assert!(
        app.store.events[0]
            .facts()
            .rrule
            .as_ref()
            .unwrap()
            .contains("BYDAY=TU,TH")
    );
    let actual = app
        .occurrences(day("2026-09-21"), day("2026-10-10"))
        .unwrap();
    assert_eq!(
        actual
            .iter()
            .map(|event| event.occurrence.date)
            .collect::<Vec<_>>(),
        ["2026-09-22", "2026-10-06", "2026-10-08"].map(day)
    );
    assert!(
        actual
            .iter()
            .all(|event| event.occurrence.start == Time(435))
    );
    key(&mut app, 'u');
    assert_eq!(app.store.raw(&path).unwrap(), original);
}

#[test]
fn linked_recurrences_count_each_occurrence_and_skips_restore_allocation() {
    let (_dir, mut app) = app();
    app.store
        .create_task(Document {
            facts: Task {
                title: "Proposal".into(),
                deadline: date(),
                minutes: 180,
                extra: Default::default(),
            },
            body: String::new(),
        })
        .unwrap();
    let mut doc = series("FREQ=WEEKLY;COUNT=3");
    doc.facts.task = Some(app.store.tasks[0].link());
    app.store.create_event(doc).unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    key(&mut app, 'd');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 120);
    assert_eq!(
        app.store.tasks[0]
            .facts()
            .unblocked(app.store.allocated(&app.store.tasks[0])),
        60
    );
    key(&mut app, 'u');
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    let mut unbounded = series("FREQ=WEEKLY");
    unbounded.facts.task = Some(app.store.tasks[0].link());
    app.store.create_event(unbounded).unwrap();
    assert_eq!(app.store.allocated(&app.store.tasks[0]), u32::MAX);
}

#[test]
fn timezone_conversion_splits_midnight_and_delete_uses_source_date() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=DAILY;COUNT=2");
    doc.facts.start = Time(990); // 4:30pm Vancouver = 11:30pm UTC in September.
    doc.facts.end = Time(1080);
    doc.facts.timezone = Some("America/Vancouver".into());
    app.store.create_event(doc).unwrap();
    let all = app.occurrences(date(), date() + Days::new(2)).unwrap();
    assert_eq!(all.len(), 4);
    assert_eq!(
        (all[0].occurrence.start, all[0].occurrence.end),
        (Time(1410), Time(1440))
    );
    app.date += chrono::Duration::days(1);
    app.time = Time(0);
    assert_eq!(
        app.hovered_occurrence().unwrap().occurrence.source_date,
        date()
    );
    key(&mut app, 'd');
    assert_eq!(app.store.events[0].facts().skips, vec![date()]);
    assert!(app.hovered_event().is_none());
    assert_eq!(
        app.occurrences(date(), date() + Days::new(2))
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn e_uses_the_hovered_repeat_and_advances_past_skipped_occurrences() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=WEEKLY;COUNT=4");
    doc.facts.start = Time(422);
    doc.facts.end = Time(497);
    doc.facts.skips = vec![date() + Days::new(14)];
    app.store.create_event(doc).unwrap();
    app.date = app.date + Days::new(7);
    app.time = Time(450);
    key(&mut app, 'e');
    assert_eq!((app.date, app.time), (date() + Days::new(7), Time(495)));
    assert_eq!(
        app.hovered_occurrence().unwrap().occurrence.source_date,
        app.date
    );
    key(&mut app, 'e');
    assert_eq!((app.date, app.time), (date() + Days::new(21), Time(495)));
    assert_eq!(app.store.events[0].facts().date, date());
    assert_eq!(app.store.events[0].facts().end, Time(497));
}

#[test]
fn e_follows_the_whole_converted_block_through_midnight() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=DAILY;COUNT=2");
    doc.facts.start = Time(990);
    doc.facts.end = Time(1080);
    doc.facts.timezone = Some("America/Vancouver".into());
    app.store.create_event(doc).unwrap();
    app.time = Time(1425);
    key(&mut app, 'e');
    assert_eq!((app.date, app.time), (date() + Days::new(1), Time(45)));
    assert_eq!(
        app.hovered_occurrence().unwrap().occurrence.source_date,
        date()
    );
    key(&mut app, ' ');
    assert!(matches!(
        app.mode,
        Mode::Stretch {
            boundary: callen::app::Boundary::End,
            ..
        }
    ));
    press(&mut app, KeyCode::Esc);
    key(&mut app, 'e');
    assert_eq!((app.date, app.time), (date() + Days::new(2), Time(45)));
    assert_eq!(
        app.hovered_occurrence().unwrap().occurrence.source_date,
        date() + Days::new(1)
    );
}

#[test]
fn series_editor_reload_undo_and_display_zone_changes_refresh_views_and_allocation() {
    let (_dir, mut app) = app();
    app.store
        .create_task(Document {
            facts: Task {
                title: "Proposal".into(),
                deadline: date(),
                minutes: 300,
                extra: Default::default(),
            },
            body: String::new(),
        })
        .unwrap();
    let mut doc = series("FREQ=WEEKLY;COUNT=3");
    doc.facts.task = Some(app.store.tasks[0].link());
    app.store.create_event(doc).unwrap();
    app.store.save().unwrap();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    let to = day("2026-10-20");
    assert_eq!(app.occurrences(date(), to).unwrap().len(), 3);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    let mut edited = Document::<Event>::parse(&app.store.editor_text(&path).unwrap()).unwrap();
    assert_eq!(edited.facts.task.as_deref(), Some("Proposal"));
    edited.facts.title = "Edited routine".into();
    edited.facts.rrule = Some("FREQ=WEEKLY;COUNT=2".into());
    edited.facts.end = Time(450);
    edited.facts.skips.push(date());
    app.store
        .editor_finished(&path, original.clone(), Some(edited.encode().unwrap()))
        .unwrap();
    assert_eq!(app.occurrences(date(), to).unwrap().len(), 1);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 30);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    key(&mut app, 'u');
    assert_eq!(app.occurrences(date(), to).unwrap().len(), 3);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 180);
    let external = original.replace("COUNT=3", "COUNT=4");
    fs::write(&path, &external).unwrap();
    key(&mut app, 'r');
    assert_eq!(app.occurrences(date(), to).unwrap().len(), 4);
    assert_eq!(app.store.allocated(&app.store.tasks[0]), 240);
    app.config.timezone = "America/Vancouver".into();
    assert!(
        app.occurrences(date(), to)
            .unwrap()
            .iter()
            .all(|event| event.occurrence.start == Time(0))
    );
}

#[test]
fn moving_a_midnight_conversion_moves_the_whole_block_and_previews_the_series() {
    let (_dir, mut app) = app();
    let mut doc = series("FREQ=DAILY;COUNT=2");
    doc.facts.start = Time(990);
    doc.facts.end = Time(1080);
    doc.facts.timezone = Some("America/Vancouver".into());
    app.store.create_event(doc).unwrap();
    let path = app.store.events[0].path.clone();
    let original = app.store.raw(&path).unwrap();
    app.date = date() + Days::new(1);
    app.time = Time(0); // Hover the continuation of the first block.
    key(&mut app, 'm');
    assert_eq!((app.date, app.time), (date(), Time(1410)));
    key(&mut app, 'l');
    assert_eq!(app.time, Time(1425));
    let (_, preview) = app
        .move_preview(date(), date() + Days::new(3))
        .unwrap()
        .unwrap();
    assert_eq!(preview.len(), 4);
    assert_eq!((preview[0].start, preview[0].end), (Time(1425), Time(1440)));
    assert_eq!((preview[1].start, preview[1].end), (Time(0), Time(75)));
    assert_eq!(app.store.raw(&path).unwrap(), original);
    press(&mut app, KeyCode::Esc);
    assert_eq!((app.date, app.time), (date() + Days::new(1), Time(0)));
    key(&mut app, 'm');
    key(&mut app, 'j');
    key(&mut app, 'm');
    assert_eq!(app.store.events[0].facts().date, date() + Days::new(1));
    assert_eq!(
        (
            app.store.events[0].facts().start,
            app.store.events[0].facts().end
        ),
        (Time(990), Time(1080))
    );
    key(&mut app, 'u');
    assert_eq!(app.store.raw(&path).unwrap(), original);
}

#[test]
fn invalid_recurrence_never_saves_or_silently_becomes_a_oneoff() {
    let (dir, mut app) = app();
    for rule in [
        "FREQ=BOGUS",
        "FREQ=WEEKLY;INTERVAL=0",
        "FREQ=DAILY;COUNT=0",
        "FREQ=DAILY;COUNT=2;COUNT=3",
        "FREQ=HOURLY",
        "FREQ=DAILY;BYHOUR=9",
        "FREQ=DAILY\nEXRULE:FREQ=DAILY",
    ] {
        assert!(app.store.create_event(series(rule)).is_err(), "{rule}");
    }
    let mut doc = series("FREQ=WEEKLY");
    doc.facts.timezone = Some("Somewhere".into());
    assert!(app.store.create_event(doc).is_err());
    assert!(app.store.events.is_empty());
    assert_eq!(fs::read_dir(dir.path().join("events")).unwrap().count(), 0);
    let mut doc = series("FREQ=DAILY;COUNT=3");
    doc.facts.skips.push(date());
    assert_eq!(
        Schedule::new(&doc.facts).unwrap().allocation(&doc.facts),
        120
    );
    assert_eq!(
        app.handle(KeyEvent::new(KeyCode::Char('Z'), KeyModifiers::NONE))
            .unwrap(),
        Effect::None
    );
}
