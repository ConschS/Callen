//! Timezone removal must not make existing calendars fail to load.

use callen::{
    config::Config,
    form::{Form, Submission},
    model::{Event, Time},
    recurrence,
    storage::{Document, Store},
};
use chrono::NaiveDate;
use std::{fs, process::Command};

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn event_text(metadata: &str) -> String {
    format!(
        "---\ntitle: Exam\ndate: 2026-03-08\nstart: '02:30'\nend: '03:30'\ncolor: 2\n{metadata}---\n\nKeep exam notes.\n"
    )
}

#[test]
fn legacy_timezone_is_inert_on_oneoffs_and_series_and_preserves_written_times() {
    for rule in ["", "rrule: FREQ=WEEKLY;COUNT=3\n"] {
        let raw = event_text(&format!("{rule}timezone: Not/Even/A/Zone\n"));
        let document = Document::<Event>::parse(&raw).unwrap();
        document.facts.validate().unwrap();
        let occurrences =
            recurrence::occurrences(&document.facts, date("2026-03-08"), date("2026-03-31"))
                .unwrap();
        assert_eq!(occurrences.len(), if rule.is_empty() { 1 } else { 3 });
        assert!(
            occurrences
                .iter()
                .all(|occ| occ.start == Time(150) && occ.end == Time(210))
        );
        assert_eq!(occurrences[0].date, date("2026-03-08"));
        // The obsolete field is ordinary extra metadata, not an active setting.
        assert!(
            document
                .encode()
                .unwrap()
                .contains("timezone: Not/Even/A/Zone")
        );
        assert_eq!(document.body, "\nKeep exam notes.\n");
    }
}

#[test]
fn legacy_config_timezone_is_ignored_but_other_unknown_settings_still_fail() {
    let config =
        Config::parse("timezone: Not/Even/A/Zone\nstart_hour: 6\nend_hour: 23\nslot_minutes: 30\n")
            .unwrap();
    assert_eq!(
        (config.start_hour, config.end_hour, config.slot_minutes),
        (6, 23, 30)
    );
    assert!(
        !serde_yaml_ng::to_string(&config)
            .unwrap()
            .contains("timezone")
    );
    assert!(Config::parse("typo_setting: true\n").is_err());
}

#[test]
fn event_form_has_no_timezone_and_never_writes_it_for_new_events() {
    let mut form = Form::event(date("2026-03-08"), Time(150), None);
    assert_eq!(form.fields.len(), 8);
    assert!(
        !form
            .fields
            .iter()
            .any(|field| field.label.to_lowercase().contains("zone"))
    );
    form.fields[0].value = "Early".into();
    for repeat in ["", "weekly"] {
        form.fields[5].value = repeat.into();
        form.fields[6].value = if repeat.is_empty() { "" } else { "3 times" }.into();
        let Submission::Event(document) = form.submit().unwrap() else {
            panic!()
        };
        assert!(!document.encode().unwrap().contains("timezone:"));
        assert_eq!(document.facts.start, Time(150));
    }
}

#[test]
fn legacy_files_start_validate_edit_save_and_undo_without_timezone_errors() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("events")).unwrap();
    let path = dir.path().join("events/Exam.md");
    let raw = event_text("timezone: America/Vancouver\n");
    fs::write(&path, &raw).unwrap();
    let config_path = dir.path().join("config.yaml");
    fs::write(&config_path, "timezone: Not/A/Zone\nstart_hour: 6\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_callen"))
        .arg("--data-dir")
        .arg(dir.path())
        .arg("--check")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 events, 0 tasks"));
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    let mut store = Store::open(dir.path().to_owned()).unwrap();
    let mut document = store.events[0].document.clone();
    document.facts = recurrence::move_event(
        &document.facts,
        date("2026-03-08"),
        date("2026-03-09"),
        Time(150),
    )
    .unwrap();
    store.update_event(&path, document).unwrap();
    store.save().unwrap();
    let mut reopened = Store::open(dir.path().to_owned()).unwrap();
    assert_eq!(reopened.events[0].facts().date, date("2026-03-09"));
    assert_eq!(reopened.events[0].facts().start, Time(150));
    reopened.set_editor("nvim").unwrap();
    reopened.save().unwrap();
    assert!(
        !fs::read_to_string(config_path)
            .unwrap()
            .contains("timezone")
    );
    store.undo().unwrap();
    assert_eq!(store.raw(&path).unwrap(), raw);
}
