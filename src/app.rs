//! Input transitions and application state. Drawing never mutates calendar data.

use std::{cell::RefCell, collections::BTreeSet, path::PathBuf};

use anyhow::{Result, ensure};
use chrono::{Datelike, Days, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::{
    config::Config,
    form::{Form, Submission},
    model::{TaskKind, Time},
    recurrence::{self, Occurrence, Schedule},
    storage::Store,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Calendar,
    Tasks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    Start,
    End,
}

#[derive(Clone, Debug)]
pub enum Mode {
    Browse,
    Help {
        scroll: u16,
    },
    Form(Form),
    Place {
        start: Time,
        end: Time,
    },
    Stretch {
        path: PathBuf,
        boundary: Boundary,
        source_date: NaiveDate,
    },
    Move {
        path: PathBuf,
        from_date: NaiveDate,
        source_date: NaiveDate,
        from_start: Time,
        date: NaiveDate,
        start: Time,
        cursor_date: NaiveDate,
        cursor_time: Time,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    Edit(PathBuf),
}

struct Search {
    query: String,
    current: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarOccurrence {
    pub event_index: usize,
    pub occurrence: Occurrence,
}

pub struct MovePreview {
    pub event_index: usize,
    pub source_date: NaiveDate,
    pub occurrences: Vec<Occurrence>,
}

#[derive(Clone, Debug)]
pub struct TaskRow {
    pub index: usize,
    pub depth: usize,
}

struct OccurrenceCache {
    revision: u64,
    timezone: String,
    from: NaiveDate,
    to: NaiveDate,
    occurrences: Vec<CalendarOccurrence>,
}

pub struct App {
    pub store: Store,
    pub config: Config,
    pub screen: Screen,
    pub mode: Mode,
    pub date: NaiveDate,
    pub time: Time,
    pub view_start: u16,
    pub visible_slots: u16,
    pub first_date: NaiveDate,
    pub task_index: usize,
    pub carried_task: Option<String>,
    pub message: Option<String>,
    overlap_index: usize,
    search: Option<Search>,
    quit_prefix: Option<char>,
    task_jump_prefix: bool,
    collapsed_tasks: BTreeSet<PathBuf>,
    task_selection: Option<PathBuf>,
    occurrence_cache: RefCell<Option<OccurrenceCache>>,
}

impl App {
    pub fn new(store: Store, config: Config, today: NaiveDate) -> Self {
        let start = config.start_hour * 60;
        let slots = (config.end_hour - config.start_hour) * 60 / config.slot_minutes;
        Self {
            store,
            config,
            screen: Screen::Calendar,
            mode: Mode::Browse,
            date: today,
            time: Time(start),
            view_start: start,
            visible_slots: slots,
            first_date: today - Days::new(u64::from(today.weekday().num_days_from_sunday())),
            task_index: 0,
            carried_task: None,
            message: None,
            overlap_index: 0,
            search: None,
            quit_prefix: None,
            task_jump_prefix: false,
            collapsed_tasks: BTreeSet::new(),
            task_selection: None,
            occurrence_cache: RefCell::new(None),
        }
    }

    pub fn week_start(&self) -> NaiveDate {
        self.date - Days::new(u64::from(self.date.weekday().num_days_from_sunday()))
    }

    pub fn fit_width(&mut self, width: u16) {
        let preferred =
            (self.config.end_hour - self.config.start_hour) * 60 / self.config.slot_minutes;
        // One character of content and one separator per time cell.
        self.visible_slots = preferred.min(width.saturating_sub(13).div_euclid(2).max(1));
        self.reveal_cursor();
    }

    pub fn hovered_event(&self) -> Option<usize> {
        self.hovered_occurrence()
            .map(|occurrence| occurrence.event_index)
    }

    pub fn occurrences(&self, from: NaiveDate, to: NaiveDate) -> Result<Vec<CalendarOccurrence>> {
        if let Some(cache) = self.occurrence_cache.borrow().as_ref()
            && cache.revision == self.store.revision()
            && cache.timezone == self.config.timezone
            && cache.from <= from
            && cache.to >= to
        {
            return Ok(cache
                .occurrences
                .iter()
                .filter(|event| (from..=to).contains(&event.occurrence.date))
                .cloned()
                .collect());
        }
        let zone = self.config.timezone.parse::<chrono_tz::Tz>()?;
        let mut result = Vec::new();
        for (event_index, record) in self.store.events.iter().enumerate() {
            for occurrence in recurrence::occurrences(record.facts(), from, to, zone)? {
                result.push(CalendarOccurrence {
                    event_index,
                    occurrence,
                });
            }
        }
        result.sort_by(|a, b| {
            (
                a.occurrence.date,
                a.occurrence.start,
                &self.store.events[a.event_index].path,
                a.occurrence.source_date,
            )
                .cmp(&(
                    b.occurrence.date,
                    b.occurrence.start,
                    &self.store.events[b.event_index].path,
                    b.occurrence.source_date,
                ))
        });
        *self.occurrence_cache.borrow_mut() = Some(OccurrenceCache {
            revision: self.store.revision(),
            timezone: self.config.timezone.clone(),
            from,
            to,
            occurrences: result.clone(),
        });
        Ok(result)
    }

    pub fn hovered_occurrence(&self) -> Option<CalendarOccurrence> {
        let matches: Vec<_> = self
            .occurrences(self.date, self.date)
            .ok()?
            .into_iter()
            .filter(|event| {
                event.occurrence.start.0 < self.time.0.saturating_add(self.config.slot_minutes)
                    && event.occurrence.end > self.time
            })
            .collect();
        matches
            .get(self.overlap_index % matches.len().max(1))
            .cloned()
    }

    pub fn move_preview(&self, from: NaiveDate, to: NaiveDate) -> Result<Option<MovePreview>> {
        let Mode::Move {
            path,
            from_date,
            from_start,
            source_date,
            date,
            start,
            ..
        } = &self.mode
        else {
            return Ok(None);
        };
        let (index, record) = self
            .store
            .events
            .iter()
            .enumerate()
            .find(|(_, event)| &event.path == path)
            .ok_or_else(|| anyhow::anyhow!("Event is no longer loaded"))?;
        let zone = self.config.timezone.parse::<chrono_tz::Tz>()?;
        let event = if date == from_date && start == from_start {
            record.facts().clone()
        } else {
            recurrence::move_event(record.facts(), *source_date, *date, *start, zone)?
        };
        Ok(Some(MovePreview {
            event_index: index,
            source_date: *source_date,
            occurrences: recurrence::occurrences(&event, from, to, zone)?
                .into_iter()
                .filter(|occ| occ.source_date == *source_date)
                .collect(),
        }))
    }

    pub fn handle(&mut self, key: KeyEvent) -> Result<Effect> {
        self.task_selection = self
            .selected_task_index()
            .map(|index| self.store.tasks[index].path.clone());
        let revision = self.store.revision();
        let creating_task = matches!(&self.mode, Mode::Form(form) if matches!(form.kind, crate::form::Kind::Task { .. }));
        let result = self.handle_inner(key);
        if self.store.revision() != revision && !creating_task && self.screen == Screen::Tasks {
            self.normalize();
        }
        self.task_selection = self
            .selected_task_index()
            .map(|index| self.store.tasks[index].path.clone());
        result
    }

    fn handle_inner(&mut self, key: KeyEvent) -> Result<Effect> {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Ok(Effect::Quit);
        }
        if self.message.is_some() {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                self.message = None;
            }
            return Ok(Effect::None);
        }
        if key.code == KeyCode::Esc {
            let task_jump_pending = std::mem::take(&mut self.task_jump_prefix);
            if self.quit_prefix.take().is_some() || task_jump_pending {
                return Ok(Effect::None);
            }
            if let Mode::Place { start, .. } = self.mode {
                self.time = start;
                self.reveal_cursor();
            }
            if let Mode::Move {
                cursor_date,
                cursor_time,
                ..
            } = self.mode
            {
                self.focus_date(cursor_date)?;
                self.time = cursor_time;
                self.reveal_cursor();
            }
            if matches!(self.mode, Mode::Browse) {
                self.carried_task = None;
                self.search = None;
            }
            self.mode = Mode::Browse;
            return Ok(Effect::None);
        }
        if let Mode::Move {
            path,
            from_date,
            source_date,
            from_start,
            date,
            start,
            cursor_date,
            cursor_time,
        } = self.mode.clone()
        {
            match key.code {
                KeyCode::Enter | KeyCode::Char('m') => {
                    let record = self
                        .store
                        .events
                        .iter()
                        .find(|event| event.path == path)
                        .ok_or_else(|| anyhow::anyhow!("Event is no longer loaded"))?;
                    let mut document = record.document.clone();
                    if date != from_date || start != from_start {
                        document.facts = recurrence::move_event(
                            record.facts(),
                            source_date,
                            date,
                            start,
                            self.config.timezone.parse::<chrono_tz::Tz>()?,
                        )?;
                        self.store.update_event(&path, document)?;
                    }
                    self.mode = Mode::Browse;
                    self.focus_date(date)?;
                    self.time = start;
                    self.focus_instance(&path, source_date)?;
                    return Ok(Effect::None);
                }
                KeyCode::Char('j') | KeyCode::Down => self.move_date(1),
                KeyCode::Char('k') | KeyCode::Up => self.move_date(-1),
                KeyCode::Char(']') | KeyCode::PageDown => self.move_week(1),
                KeyCode::Char('[') | KeyCode::PageUp => self.move_week(-1),
                KeyCode::Char('h' | 'l') | KeyCode::Left | KeyCode::Right => {
                    let record = self
                        .store
                        .events
                        .iter()
                        .find(|event| event.path == path)
                        .ok_or_else(|| anyhow::anyhow!("Event is no longer loaded"))?;
                    let direction = if matches!(key.code, KeyCode::Char('h') | KeyCode::Left) {
                        -1
                    } else {
                        1
                    };
                    self.time = Time(
                        (i32::from(start.0) + direction * i32::from(self.config.slot_minutes))
                            .clamp(
                                0,
                                if record.facts().rrule.is_some() {
                                    1439
                                } else {
                                    1440 - record.facts().span(source_date).duration() as i32
                                },
                            ) as u16,
                    );
                    self.reveal_cursor();
                }
                _ => return Ok(Effect::None),
            }
            self.mode = Mode::Move {
                path,
                from_date,
                source_date,
                from_start,
                date: self.date,
                start: self.time,
                cursor_date,
                cursor_time,
            };
            return Ok(Effect::None);
        }
        match &mut self.mode {
            Mode::Help { scroll } => {
                match key.code {
                    KeyCode::Char('j') | KeyCode::Down => {
                        *scroll = scroll.saturating_add(1).min(40)
                    }
                    KeyCode::Char('k') | KeyCode::Up => *scroll = scroll.saturating_sub(1),
                    _ => (),
                }
                return Ok(Effect::None);
            }
            Mode::Form(_) => {
                self.handle_form(key);
                return Ok(Effect::None);
            }
            Mode::Place { start, end } => {
                let step = self.config.slot_minutes;
                match key.code {
                    KeyCode::Char('l') | KeyCode::Right => end.0 = (end.0 + step).min(1440),
                    KeyCode::Char('h') | KeyCode::Left => {
                        end.0 = end.0.saturating_sub(step).max(start.0 + step)
                    }
                    KeyCode::Enter | KeyCode::Char('a') => {
                        let (start, end) = (*start, *end);
                        self.time = start;
                        self.mode = Mode::Form(self.event_form(start, end));
                        self.reveal_cursor();
                        return Ok(Effect::None);
                    }
                    _ => return Ok(Effect::None),
                }
                self.time = Time(end.0 - step);
                self.reveal_cursor();
                return Ok(Effect::None);
            }
            Mode::Stretch {
                path,
                boundary,
                source_date,
            } => {
                let (path, boundary, source_date) = (path.clone(), *boundary, *source_date);
                match key.code {
                    KeyCode::Char(' ') | KeyCode::Enter => self.mode = Mode::Browse,
                    KeyCode::Char('h') | KeyCode::Left => {
                        self.stretch(&path, source_date, boundary, -1)?
                    }
                    KeyCode::Char('l') | KeyCode::Right => {
                        self.stretch(&path, source_date, boundary, 1)?
                    }
                    KeyCode::Char('u') => {
                        self.store.undo()?;
                        self.follow_boundary(&path, boundary);
                    }
                    _ => (),
                }
                return Ok(Effect::None);
            }
            Mode::Browse => (),
            Mode::Move { .. } => unreachable!("move keys are handled above"),
        }
        if std::mem::take(&mut self.task_jump_prefix)
            && self.screen == Screen::Tasks
            && key.code == KeyCode::Char('g')
        {
            self.task_index = 0;
            return Ok(Effect::None);
        }
        if let Some(prefix) = self.quit_prefix.take() {
            match (prefix, key.code) {
                ('Z', KeyCode::Char('Z')) => {
                    self.store.save()?;
                    return Ok(Effect::Quit);
                }
                ('Z' | 'Q', KeyCode::Char('Q')) => return Ok(Effect::Quit),
                _ => (),
            }
        }
        match key.code {
            KeyCode::Char(prefix @ ('Q' | 'Z')) => self.quit_prefix = Some(prefix),
            KeyCode::Char('?') => self.mode = Mode::Help { scroll: 0 },
            KeyCode::Tab | KeyCode::Char('t') => {
                self.search = None;
                self.screen = match self.screen {
                    Screen::Calendar => Screen::Tasks,
                    Screen::Tasks => Screen::Calendar,
                }
            }
            KeyCode::Char('u') => {
                self.store.undo()?;
                self.normalize();
            }
            KeyCode::Char('r') => {
                self.store.reload()?;
                self.normalize();
            }
            KeyCode::Char('a') => {
                self.mode = match self.screen {
                    Screen::Calendar => Mode::Place {
                        start: self.time,
                        end: Time(self.time.0 + self.config.slot_minutes),
                    },
                    Screen::Tasks => Mode::Form(Form::task(self.date)),
                };
            }
            KeyCode::Char('g') if self.screen == Screen::Tasks => self.task_jump_prefix = true,
            KeyCode::Char('g') => self.mode = Mode::Form(Form::go_to_date()),
            KeyCode::Char(':') => self.mode = Mode::Form(Form::command()),
            KeyCode::Char('/') => self.mode = Mode::Form(Form::search()),
            KeyCode::Char('n') if self.search.is_some() => self.cycle_search(false)?,
            KeyCode::Char('N') if self.search.is_some() => self.cycle_search(true)?,
            KeyCode::Char('d') => {
                if self.screen == Screen::Calendar
                    && let Some(hovered) = self.hovered_occurrence()
                {
                    let record = &self.store.events[hovered.event_index];
                    let path = record.path.clone();
                    if record.facts().rrule.is_some() {
                        let mut document = record.document.clone();
                        document
                            .facts
                            .overrides
                            .remove(&hovered.occurrence.source_date);
                        document.facts.skips.push(hovered.occurrence.source_date);
                        document.facts.skips.sort_unstable();
                        document.facts.skips.dedup();
                        self.store.update_event(&path, document)?;
                    } else {
                        self.store.delete(&path)?;
                    }
                    self.normalize();
                } else if self.screen == Screen::Tasks
                    && let Some(path) = self.hovered_path()
                {
                    self.store.delete(&path)?;
                    self.normalize();
                }
            }
            KeyCode::Char('o') => {
                if let Some(path) = self.hovered_path() {
                    return Ok(Effect::Edit(path));
                }
            }
            _ => match self.screen {
                Screen::Calendar => self.calendar_key(key)?,
                Screen::Tasks => self.task_key(key)?,
            },
        }
        Ok(Effect::None)
    }

    fn handle_form(&mut self, key: KeyEvent) {
        let Mode::Form(mut form) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return;
        };
        if key.code != KeyCode::Enter {
            form.input(key);
            self.mode = Mode::Form(form);
            return;
        }
        if let Err(error) = form
            .submit()
            .and_then(|submission| self.submit_form(submission))
        {
            form.error = Some(format!("{error:#}"));
            self.mode = Mode::Form(form);
        }
    }

    fn submit_form(&mut self, submission: Submission) -> Result<()> {
        match submission {
            Submission::Event(document) => {
                self.store.create_event(document)?;
                self.carried_task = None;
            }
            Submission::Task(document) => {
                let paths: BTreeSet<_> = self
                    .store
                    .tasks
                    .iter()
                    .map(|task| task.path.clone())
                    .collect();
                self.store.create_task(document)?;
                let path = self
                    .store
                    .tasks
                    .iter()
                    .find(|task| !paths.contains(&task.path))
                    .unwrap()
                    .path
                    .clone();
                self.focus_path(&path)?;
            }
            Submission::Command(command) => self.run_command(&command)?,
            Submission::GoToDate(date) => {
                self.focus_date(date)?;
                if self.screen != Screen::Calendar {
                    self.search = None;
                }
                self.screen = Screen::Calendar;
            }
            Submission::Search(query) => {
                let matches = self.search_matches(&query);
                let path = matches
                    .first()
                    .ok_or_else(|| anyhow::anyhow!("No matching titles"))?;
                self.focus_path(path)?;
                self.search = Some(Search {
                    query,
                    current: path.clone(),
                });
            }
        }
        Ok(())
    }

    fn run_command(&mut self, command: &str) -> Result<()> {
        let command = command.trim_start_matches(':').trim();
        if command.is_empty() {
            return Ok(());
        }
        if command == "w" {
            return self.store.save();
        }
        if command == "help" {
            self.message = Some(
                ":w  Save all pending changes\n\
                 ZZ  Save and exit · ZQ / QQ  Exit without saving\n\
                 :set editor <command>  Change your editor (e.g. code --wait)\n\
                 :set editor?  Show the current editor\n\
                 :set show-completed true/false  Show or hide finished tasks\n\
                 Esc cancels a command; Ctrl-U clears it."
                    .into(),
            );
            return Ok(());
        }
        let (name, setting) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        ensure!(name == "set", "Unknown command; use :help to list commands");
        let setting = setting.trim();
        if setting == "show-completed?" {
            self.message = Some(format!("Show completed: {}", self.config.show_completed));
            return Ok(());
        }
        if let Some(value) = setting
            .strip_prefix("show-completed ")
            .or_else(|| setting.strip_prefix("show-completed="))
        {
            let show = match value.trim() {
                "true" => true,
                "false" => false,
                _ => anyhow::bail!("Use :set show-completed true or false"),
            };
            self.store.set_show_completed(show)?;
            self.normalize();
            return Ok(());
        }
        if matches!(setting, "editor" | "editor?") {
            self.message = Some(format!("Editor: {}", self.config.editor_command()));
            return Ok(());
        }
        let editor = setting.strip_prefix("editor=").or_else(|| {
            setting
                .strip_prefix("editor")
                .filter(|rest| rest.starts_with(char::is_whitespace))
        });
        let editor = editor.ok_or_else(|| {
            anyhow::anyhow!("Use :set editor <command> or :set show-completed true/false")
        })?;
        self.store.set_editor(editor.trim())?;
        self.config.editor = self.store.current_config()?.editor;
        Ok(())
    }

    pub fn quit_prefix(&self) -> Option<char> {
        self.quit_prefix
    }

    pub fn task_jump_pending(&self) -> bool {
        self.task_jump_prefix
    }

    fn focus_date(&mut self, date: NaiveDate) -> Result<()> {
        let first = date
            .checked_sub_days(Days::new(u64::from(date.weekday().num_days_from_sunday())))
            .filter(|first| first.checked_add_days(Days::new(6)).is_some())
            .ok_or_else(|| anyhow::anyhow!("Date is out of the supported range"))?;
        self.date = date;
        self.first_date = first;
        self.overlap_index = 0;
        Ok(())
    }

    pub fn search_query(&self) -> Option<&str> {
        self.search.as_ref().map(|search| search.query.as_str())
    }

    fn search_matches(&self, query: &str) -> Vec<PathBuf> {
        let query = query.to_lowercase();
        match self.screen {
            Screen::Calendar => self
                .store
                .events
                .iter()
                .filter(|event| event.facts().title.to_lowercase().contains(&query))
                .map(|event| event.path.clone())
                .collect(),
            Screen::Tasks => {
                let summaries = self.store.task_forest().summaries(&self.store);
                self.store
                    .tasks
                    .iter()
                    .enumerate()
                    .filter(|(index, task)| {
                        task.facts().title.to_lowercase().contains(&query)
                            && (self.config.show_completed || !summaries[*index].completed)
                    })
                    .map(|(_, task)| task.path.clone())
                    .collect()
            }
        }
    }

    fn cycle_search(&mut self, reverse: bool) -> Result<()> {
        let Some(search) = &self.search else {
            return Ok(());
        };
        let matches = self.search_matches(&search.query);
        ensure!(
            !matches.is_empty(),
            "No matching titles remain; Esc clears the search"
        );
        let index = match matches.iter().position(|path| path == &search.current) {
            Some(index) if reverse => (index + matches.len() - 1) % matches.len(),
            Some(index) => (index + 1) % matches.len(),
            None if reverse => matches.len() - 1,
            None => 0,
        };
        let path = &matches[index];
        self.focus_path(path)?;
        if let Some(search) = &mut self.search {
            search.current = path.clone();
        }
        Ok(())
    }

    fn focus_path(&mut self, path: &std::path::Path) -> Result<()> {
        match self.screen {
            Screen::Calendar => {
                let Some(index) = self
                    .store
                    .events
                    .iter()
                    .position(|event| event.path == path)
                else {
                    return Ok(());
                };
                let current = self
                    .occurrences(self.date, self.date)?
                    .into_iter()
                    .filter(|occurrence| occurrence.event_index == index)
                    .min_by_key(|occurrence| occurrence.occurrence.start.0.abs_diff(self.time.0));
                let target = match current {
                    Some(current) => Some(current),
                    None => self
                        .nearest_record(index, (self.date, self.time), false, true, None)?
                        .or(self.nearest_record(
                            index,
                            (self.date, self.time),
                            true,
                            true,
                            None,
                        )?),
                }
                .ok_or_else(|| anyhow::anyhow!("This series has no remaining occurrences"))?;
                self.focus_occurrence(target)?;
            }
            Screen::Tasks => {
                if let Some(index) = self.store.tasks.iter().position(|task| task.path == path) {
                    let forest = self.store.task_forest();
                    if forest.summaries(&self.store)[index].completed && !self.config.show_completed
                    {
                        self.message = Some("This task is complete. Use :set show-completed true to view or reopen it.".into());
                        return Ok(());
                    }
                    let mut parent = forest.parents[index];
                    while let Some(index) = parent {
                        self.collapsed_tasks.remove(&self.store.tasks[index].path);
                        parent = forest.parents[index];
                    }
                    if let Some(row) = self.task_rows().iter().position(|row| row.index == index) {
                        self.task_index = row;
                        self.task_selection = Some(path.into());
                    }
                }
            }
        }
        Ok(())
    }

    pub fn normalize(&mut self) {
        if let Ok(config) = self.store.current_config() {
            self.config.editor = config.editor;
            self.config.show_completed = config.show_completed;
        }
        if let Some(path) = self.task_selection.clone()
            && let Some(index) = self.store.tasks.iter().position(|task| task.path == path)
        {
            let forest = self.store.task_forest();
            if self.config.show_completed || !forest.summaries(&self.store)[index].completed {
                let mut parent = forest.parents[index];
                while let Some(index) = parent {
                    self.collapsed_tasks.remove(&self.store.tasks[index].path);
                    parent = forest.parents[index];
                }
            }
        }
        let rows = self.task_rows();
        if let Some(path) = &self.task_selection
            && let Some(position) = rows
                .iter()
                .position(|row| &self.store.tasks[row.index].path == path)
        {
            self.task_index = position;
        } else {
            self.task_index = self.task_index.min(rows.len().saturating_sub(1));
            if let Some(index) = self
                .task_selection
                .as_ref()
                .and_then(|path| self.store.tasks.iter().position(|task| &task.path == path))
            {
                let forest = self.store.task_forest();
                let mut child = index;
                while let Some(parent) = forest.parents[child] {
                    let siblings = &forest.children[parent];
                    if let Some(position) = siblings.iter().position(|&index| index == child)
                        && let Some(row) = siblings[position + 1..]
                            .iter()
                            .find_map(|&index| rows.iter().position(|row| row.index == index))
                    {
                        self.task_index = row;
                        break;
                    }
                    if let Some(row) = rows.iter().position(|row| row.index == parent) {
                        self.task_index = row;
                        break;
                    }
                    child = parent;
                }
            }
        }
        if self.carried_task.as_ref().is_some_and(|link| {
            !self.store.tasks.iter().any(|t| {
                &t.link() == link && t.facts().kind == TaskKind::Task && !t.facts().completed
            })
        }) {
            self.carried_task = None;
        }
        self.overlap_index = 0;
    }

    fn hovered_path(&self) -> Option<PathBuf> {
        match self.screen {
            Screen::Calendar => self
                .hovered_event()
                .map(|i| self.store.events[i].path.clone()),
            Screen::Tasks => self
                .store
                .tasks
                .get(self.selected_task_index()?)
                .map(|t| t.path.clone()),
        }
    }

    fn event_form(&self, start: Time, end: Time) -> Form {
        let task = self
            .carried_task
            .as_ref()
            .and_then(|link| self.store.tasks.iter().find(|task| &task.link() == link))
            .map(|task| {
                (
                    task.link(),
                    task.facts().title.clone(),
                    task.facts().unblocked(self.store.allocated(task)),
                )
            });
        let mut form = Form::event_span(self.date, start, end, task);
        form.fields[7].value = self.config.timezone.clone();
        form
    }

    fn calendar_key(&mut self, key: KeyEvent) -> Result<()> {
        match key.code {
            KeyCode::Char('m') => {
                if let Some(hovered) = self.hovered_occurrence() {
                    let from = self
                        .date
                        .checked_sub_days(Days::new(2))
                        .unwrap_or(self.date);
                    let to = self
                        .date
                        .checked_add_days(Days::new(2))
                        .unwrap_or(self.date);
                    let primary = self
                        .occurrences(from, to)?
                        .into_iter()
                        .find(|occurrence| {
                            occurrence.event_index == hovered.event_index
                                && occurrence.occurrence.source_date
                                    == hovered.occurrence.source_date
                        })
                        .unwrap_or_else(|| hovered.clone());
                    let record = &self.store.events[hovered.event_index];
                    self.mode = Mode::Move {
                        path: record.path.clone(),
                        from_date: primary.occurrence.date,
                        source_date: hovered.occurrence.source_date,
                        from_start: primary.occurrence.start,
                        date: primary.occurrence.date,
                        start: primary.occurrence.start,
                        cursor_date: self.date,
                        cursor_time: self.time,
                    };
                    self.focus_date(primary.occurrence.date)?;
                    self.time = primary.occurrence.start;
                    self.reveal_cursor();
                }
            }
            KeyCode::Char('h') | KeyCode::Left => self.move_time(-1),
            KeyCode::Char('l') | KeyCode::Right => self.move_time(1),
            KeyCode::Char('j') | KeyCode::Down => self.move_date(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_date(-1),
            KeyCode::Char('w') => self.move_event(false)?,
            KeyCode::Char('b') => self.move_to_event_start()?,
            KeyCode::Char('e') => self.move_to_event_end()?,
            KeyCode::Char('0' | '$') => {
                self.time = Time(if key.code == KeyCode::Char('0') {
                    0
                } else {
                    1440 - self.config.slot_minutes
                });
                self.overlap_index = 0;
                self.reveal_cursor();
            }
            KeyCode::Char('q') => self.quantize_event()?,
            KeyCode::Char(']') | KeyCode::PageDown => self.move_week(1),
            KeyCode::Char('[') | KeyCode::PageUp => self.move_week(-1),
            KeyCode::Char('T') => {
                self.date = chrono::Utc::now()
                    .with_timezone(&self.config.timezone.parse::<chrono_tz::Tz>()?)
                    .date_naive();
                self.overlap_index = 0;
                self.reveal_cursor();
            }
            KeyCode::Char('n') => self.overlap_index = self.overlap_index.wrapping_add(1),
            KeyCode::Char(' ') => {
                if let Some(hovered) = self.hovered_occurrence() {
                    let event = &self.store.events[hovered.event_index];
                    // The hovered cell's center decides; ties and single-cell events use the end.
                    // Compare doubled coordinates to preserve half-minute midpoints.
                    let boundary = if self.time.0 * 2 + self.config.slot_minutes
                        < hovered.occurrence.start.0 + hovered.occurrence.end.0
                    {
                        Boundary::Start
                    } else {
                        Boundary::End
                    };
                    self.mode = Mode::Stretch {
                        path: event.path.clone(),
                        boundary,
                        source_date: hovered.occurrence.source_date,
                    };
                }
            }
            _ => (),
        }
        Ok(())
    }

    pub fn task_rows(&self) -> Vec<TaskRow> {
        let forest = self.store.task_forest();
        let summaries = forest.summaries(&self.store);
        let mut pending: Vec<_> = forest.roots.iter().rev().map(|&index| (index, 0)).collect();
        let mut rows = Vec::new();
        while let Some((index, depth)) = pending.pop() {
            if !self.config.show_completed && summaries[index].completed {
                continue;
            }
            rows.push(TaskRow { index, depth });
            if !self.collapsed_tasks.contains(&self.store.tasks[index].path) {
                pending.extend(
                    forest.children[index]
                        .iter()
                        .rev()
                        .map(|&child| (child, depth + 1)),
                );
            }
        }
        rows
    }

    pub fn selected_task_index(&self) -> Option<usize> {
        self.task_rows().get(self.task_index).map(|row| row.index)
    }

    pub fn task_collapsed(&self, index: usize) -> bool {
        self.collapsed_tasks.contains(&self.store.tasks[index].path)
    }

    fn task_key(&mut self, key: KeyEvent) -> Result<()> {
        let rows = self.task_rows();
        let selected = rows.get(self.task_index).map(|row| row.index);
        match key.code {
            KeyCode::Char('G') => self.task_index = rows.len().saturating_sub(1),
            KeyCode::Char('j') | KeyCode::Down => {
                self.task_index = (self.task_index + 1).min(rows.len().saturating_sub(1))
            }
            KeyCode::Char('k') | KeyCode::Up => self.task_index = self.task_index.saturating_sub(1),
            KeyCode::Char('A') => {
                if let Some(index) = selected {
                    let task = &self.store.tasks[index];
                    if task.facts().kind == TaskKind::Group {
                        self.collapsed_tasks.remove(&task.path);
                        self.message = Some("Select a subtask to block time for it.".into());
                        return Ok(());
                    }
                    ensure!(
                        !task.facts().completed,
                        "Reopen this task with x before scheduling more work"
                    );
                    self.carried_task = Some(task.link());
                    self.search = None;
                    self.screen = Screen::Calendar;
                }
            }
            KeyCode::Char('s') => {
                if let Some(index) = selected {
                    let task = &self.store.tasks[index];
                    ensure!(
                        task.facts().kind == TaskKind::Group,
                        "Add subtasks to a group. Create a group with a, then set Type to group."
                    );
                    self.mode = Mode::Form(Form::subtask(self.date, Some(task.parent_link())));
                }
            }
            KeyCode::Char('x') => {
                if let Some(index) = selected {
                    let task = &self.store.tasks[index];
                    ensure!(
                        task.facts().kind == TaskKind::Task,
                        "Group completion follows its subtasks; mark individual steps with x"
                    );
                    let path = task.path.clone();
                    let mut document = task.document.clone();
                    document.facts.completed = !document.facts.completed;
                    self.store.update_task(&path, document)?;
                }
            }
            KeyCode::Char('l') | KeyCode::Right => {
                if let Some(index) = selected {
                    let forest = self.store.task_forest();
                    if self.store.tasks[index].facts().kind == TaskKind::Group
                        && !self.collapsed_tasks.remove(&self.store.tasks[index].path)
                        && self.task_index + 1 < rows.len()
                        && forest.parents[rows[self.task_index + 1].index] == Some(index)
                    {
                        self.task_index += 1;
                    }
                }
            }
            KeyCode::Char('h') | KeyCode::Left => {
                if let Some(index) = selected {
                    let task = &self.store.tasks[index];
                    if task.facts().kind == TaskKind::Group && !self.task_collapsed(index) {
                        self.collapsed_tasks.insert(task.path.clone());
                    } else if let Some(parent) = self.store.task_forest().parents[index]
                        && let Some(row) = rows.iter().position(|row| row.index == parent)
                    {
                        self.task_index = row;
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }

    fn move_time(&mut self, direction: i32) {
        let step = i32::from(self.config.slot_minutes);
        self.time = Time((i32::from(self.time.0) + direction * step).clamp(0, 1440 - step) as u16);
        self.overlap_index = 0;
        self.reveal_cursor();
    }

    fn move_event(&mut self, reverse: bool) -> Result<()> {
        let hovered = self
            .hovered_occurrence()
            .map(|occ| self.occurrence_start(occ))
            .transpose()?;
        let (date, time) = hovered.as_ref().map_or((self.date, self.time), |event| {
            (event.occurrence.date, event.occurrence.start)
        });
        let mut candidates = Vec::new();
        for index in 0..self.store.events.len() {
            let anchor = hovered
                .as_ref()
                .filter(|occ| occ.event_index == index)
                .map(|occ| occ.occurrence.source_date);
            let mut candidate =
                self.nearest_record(index, (date, time), reverse, hovered.is_some(), anchor)?;
            if let (Some(current), Some(next)) = (&hovered, &candidate) {
                let current_key = (
                    date,
                    time,
                    &self.store.events[current.event_index].path,
                    current.occurrence.source_date,
                );
                let next_key = (
                    next.occurrence.date,
                    next.occurrence.start,
                    &self.store.events[index].path,
                    next.occurrence.source_date,
                );
                if (reverse && next_key >= current_key) || (!reverse && next_key <= current_key) {
                    candidate = self.nearest_record(index, (date, time), reverse, false, anchor)?;
                }
            }
            if let Some(candidate) = candidate {
                candidates.push(candidate);
            }
        }
        candidates.sort_by(|a, b| {
            (
                a.occurrence.date,
                a.occurrence.start,
                &self.store.events[a.event_index].path,
                a.occurrence.source_date,
            )
                .cmp(&(
                    b.occurrence.date,
                    b.occurrence.start,
                    &self.store.events[b.event_index].path,
                    b.occurrence.source_date,
                ))
        });
        let target = if reverse {
            candidates.pop()
        } else {
            candidates.into_iter().next()
        };
        if let Some(target) = target {
            self.focus_occurrence(target)?;
        }
        Ok(())
    }

    fn move_to_event_start(&mut self) -> Result<()> {
        if let Some(hovered) = self.hovered_occurrence() {
            let start = self.occurrence_start(hovered)?;
            let step = self.config.slot_minutes;
            if (self.date, self.time.0 / step)
                != (start.occurrence.date, start.occurrence.start.0 / step)
            {
                return self.focus_occurrence(start);
            }
        }
        self.move_event(true)
    }

    fn occurrence_start(&self, target: CalendarOccurrence) -> Result<CalendarOccurrence> {
        let from = target
            .occurrence
            .date
            .checked_sub_days(Days::new(2))
            .unwrap_or(target.occurrence.date);
        Ok(self
            .occurrences(from, target.occurrence.date)?
            .into_iter()
            .find(|event| {
                event.event_index == target.event_index
                    && event.occurrence.source_date == target.occurrence.source_date
            })
            .unwrap_or(target))
    }

    fn move_to_event_end(&mut self) -> Result<()> {
        if let Some(hovered) = self.hovered_occurrence() {
            let end = self.occurrence_end(hovered)?;
            let last_cell =
                (end.occurrence.end.0 - 1) / self.config.slot_minutes * self.config.slot_minutes;
            if (self.date, self.time) != (end.occurrence.date, Time(last_cell)) {
                return self.focus_occurrence_at(end, last_cell);
            }
        }
        self.move_event(false)?;
        if let Some(hovered) = self.hovered_occurrence() {
            let end = self.occurrence_end(hovered)?;
            let minute = end.occurrence.end.0 - 1;
            self.focus_occurrence_at(end, minute)?;
        }
        Ok(())
    }

    fn occurrence_end(&self, target: CalendarOccurrence) -> Result<CalendarOccurrence> {
        let to = target
            .occurrence
            .date
            .checked_add_days(Days::new(2))
            .unwrap_or(target.occurrence.date);
        Ok(self
            .occurrences(target.occurrence.date, to)?
            .into_iter()
            .rfind(|event| {
                event.event_index == target.event_index
                    && event.occurrence.source_date == target.occurrence.source_date
            })
            .unwrap_or(target))
    }

    fn nearest_record(
        &self,
        index: usize,
        position: (NaiveDate, Time),
        reverse: bool,
        inclusive: bool,
        source_date: Option<NaiveDate>,
    ) -> Result<Option<CalendarOccurrence>> {
        let event = self.store.events[index].facts();
        let (date, time) = position;
        let occurrence = if event.rrule.is_some() {
            Schedule::new(event)?.nearest(
                event,
                (date, time, source_date),
                self.config.timezone.parse::<chrono_tz::Tz>()?,
                reverse,
                inclusive,
            )
        } else {
            let position = (event.date, event.start);
            let matches = if reverse {
                position < (date, time) || (inclusive && position == (date, time))
            } else {
                position > (date, time) || (inclusive && position == (date, time))
            };
            matches.then_some(Occurrence {
                source_date: event.date,
                date: event.date,
                start: event.start,
                end: event.end,
            })
        };
        Ok(occurrence.map(|occurrence| CalendarOccurrence {
            event_index: index,
            occurrence,
        }))
    }

    fn focus_occurrence(&mut self, target: CalendarOccurrence) -> Result<()> {
        let minute = target.occurrence.start.0;
        self.focus_occurrence_at(target, minute)
    }

    fn focus_occurrence_at(&mut self, target: CalendarOccurrence, minute: u16) -> Result<()> {
        self.focus_date(target.occurrence.date)?;
        self.time = Time(minute / self.config.slot_minutes * self.config.slot_minutes);
        self.reveal_cursor();
        let overlaps: Vec<_> = self
            .occurrences(self.date, self.date)?
            .into_iter()
            .filter(|event| {
                event.occurrence.start.0 < self.time.0 + self.config.slot_minutes
                    && event.occurrence.end > self.time
            })
            .collect();
        if let Some(index) = overlaps.iter().position(|event| {
            event.event_index == target.event_index
                && event.occurrence.source_date == target.occurrence.source_date
        }) {
            self.overlap_index = index;
        }
        Ok(())
    }

    fn move_date(&mut self, days: i32) {
        let new = if days < 0 {
            self.date
                .checked_sub_days(Days::new(u64::from(days.unsigned_abs())))
        } else {
            self.date.checked_add_days(Days::new(days as u64))
        };
        if let Some(date) = new {
            // Keep all seven displayed days within Chrono's supported range.
            // At either limit, navigation stops just as it does at midnight.
            let _ = self.focus_date(date);
        }
        self.overlap_index = 0;
        self.reveal_cursor();
    }

    fn move_week(&mut self, direction: i32) {
        self.move_date(direction * 7);
    }

    fn reveal_cursor(&mut self) {
        let span = self.visible_slots * self.config.slot_minutes;
        if self.time.0 < self.view_start {
            self.view_start = self.time.0;
        }
        if self.time.0 >= self.view_start + span {
            self.view_start = self.time.0 + self.config.slot_minutes - span;
        }
        self.view_start = self.view_start.min(1440 - span);
        let offset = (self.date - self.first_date).num_days();
        let days = 7;
        if offset < 0 {
            self.first_date = self.first_date - Days::new(offset.unsigned_abs().div_ceil(7) * 7);
        } else if offset >= days {
            self.first_date = self.first_date + Days::new(((offset - days) as u64 / 7 + 1) * 7);
        }
    }

    fn focus_instance(&mut self, path: &std::path::Path, source_date: NaiveDate) -> Result<()> {
        let from = self
            .date
            .checked_sub_days(Days::new(2))
            .unwrap_or(self.date);
        let to = self
            .date
            .checked_add_days(Days::new(2))
            .unwrap_or(self.date);
        if let Some(target) = self.occurrences(from, to)?.into_iter().find(|occ| {
            self.store.events[occ.event_index].path == path
                && occ.occurrence.source_date == source_date
        }) {
            self.focus_occurrence(target)?;
        }
        Ok(())
    }

    fn quantize_event(&mut self) -> Result<()> {
        let Some(hovered) = self.hovered_occurrence() else {
            return Ok(());
        };
        let record = &self.store.events[hovered.event_index];
        let path = record.path.clone();
        let mut document = record.document.clone();
        let source_date = hovered.occurrence.source_date;
        let mut span = document.facts.span(source_date);
        let step = self.config.slot_minutes;
        // Nearest grid boundary, with ties going later. Keep short events
        // at least one slot long, including those at the end of the day.
        let start = ((span.start.0 + step / 2) / step * step).min(1440 - step);
        let end = ((span.end.0 + step / 2) / step * step)
            .max(start + step)
            .min(1440);
        if (span.start, span.end) == (Time(start), Time(end)) {
            return Ok(());
        }
        span.start = Time(start);
        span.end = Time(end);
        document.facts.set_span(source_date, span)?;
        self.store.update_event(&path, document)?;
        self.focus_instance(&path, source_date)?;
        Ok(())
    }

    fn stretch(
        &mut self,
        path: &std::path::Path,
        source_date: NaiveDate,
        boundary: Boundary,
        direction: i32,
    ) -> Result<()> {
        let record = self.store.events.iter().find(|event| event.path == path);
        let Some(record) = record else {
            self.mode = Mode::Browse;
            return Ok(());
        };
        let mut document = record.document.clone();
        let mut span = document.facts.span(source_date);
        let target = match boundary {
            Boundary::Start => &mut span.start,
            Boundary::End => &mut span.end,
        };
        let next = i32::from(target.0) + direction * i32::from(self.config.slot_minutes);
        ensure!(
            (0..=1440).contains(&next),
            "The boundary must stay within the day"
        );
        *target = Time(next as u16);
        document.facts.set_span(source_date, span)?;
        self.store.update_event(path, document)?;
        self.follow_boundary(path, boundary);
        Ok(())
    }

    fn follow_boundary(&mut self, path: &std::path::Path, boundary: Boundary) {
        let source_date = if let Mode::Stretch { source_date, .. } = self.mode {
            source_date
        } else {
            self.date
        };
        let from = self
            .date
            .checked_sub_days(Days::new(2))
            .unwrap_or(self.date);
        let to = self
            .date
            .checked_add_days(Days::new(2))
            .unwrap_or(self.date);
        let occurrences = self.occurrences(from, to).unwrap_or_default();
        let mut matching = occurrences.into_iter().filter(|event| {
            self.store.events[event.event_index].path == path
                && event.occurrence.source_date == source_date
        });
        let event = match boundary {
            Boundary::Start => matching.next(),
            Boundary::End => matching.next_back(),
        };
        if let Some(event) = event {
            let minute = match boundary {
                Boundary::Start => event.occurrence.start.0,
                Boundary::End => event.occurrence.end.0 - 1,
            };
            if self.focus_occurrence_at(event, minute).is_err() {
                self.mode = Mode::Browse;
            }
        } else {
            self.mode = Mode::Browse;
        }
    }
}
