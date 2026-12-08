//! Markdown persistence and byte-exact session undo/redo, including grouped subtree changes.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};
use tempfile::NamedTempFile;

use crate::{
    config::Config,
    model::{Event, Task, TaskKind},
    tasks::TaskForest,
};

#[derive(Clone, Debug)]
pub struct Document<T> {
    pub facts: T,
    /// Preserved verbatim, including whitespace after the closing delimiter.
    pub body: String,
}

impl<T: DeserializeOwned> Document<T> {
    pub fn parse(text: &str) -> Result<Self> {
        let mut lines = text.split_inclusive('\n');
        ensure!(
            lines.next().is_some_and(|line| line.trim_end() == "---"),
            "File must start with YAML front matter (---)"
        );
        let mut header = String::new();
        for line in lines.by_ref() {
            if line.trim_end() == "---" {
                return Ok(Self {
                    facts: serde_yaml_ng::from_str(&header)?,
                    body: lines.collect(),
                });
            }
            header.push_str(line);
        }
        anyhow::bail!("Missing closing --- for YAML front matter")
    }
}

impl<T: Serialize> Document<T> {
    pub fn encode(&self) -> Result<String> {
        Ok(format!(
            "---\n{}---\n{}",
            serde_yaml_ng::to_string(&self.facts)?,
            self.body
        ))
    }
}

#[derive(Clone, Debug)]
pub struct Stored<T> {
    pub path: PathBuf,
    pub document: Document<T>,
    raw: String,
}

impl<T> Stored<T> {
    pub fn facts(&self) -> &T {
        &self.document.facts
    }
}

impl Stored<Task> {
    pub fn parent_link(&self) -> String {
        format!("./{}", self.path.file_name().unwrap().to_string_lossy())
    }
    pub fn link(&self) -> String {
        format!(
            "../tasks/{}",
            self.path.file_name().unwrap().to_string_lossy()
        )
    }
}

#[derive(Clone, Debug)]
struct Change {
    path: PathBuf,
    before: Option<String>,
    after: Option<String>,
}

struct UndoEntry {
    changes: Vec<Change>,
    /// Editor drafts may be invalid; history must be able to revisit them.
    valid_before: bool,
    valid_after: bool,
}

pub struct Store {
    pub root: PathBuf,
    pub events: Vec<Stored<Event>>,
    pub tasks: Vec<Stored<Task>>,
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    pending: BTreeMap<PathBuf, Change>,
    revision: u64,
    allocation_cache: RefCell<BTreeMap<PathBuf, u32>>,
}

impl Store {
    pub fn open(root: PathBuf) -> Result<Self> {
        for name in ["events", "tasks"] {
            let folder = root.join(name);
            if folder.try_exists()? {
                validate_folder(&folder)?;
            } else {
                fs::create_dir_all(&folder)?;
            }
        }
        let mut store = Self {
            root: root.canonicalize()?,
            events: vec![],
            tasks: vec![],
            undo: vec![],
            redo: vec![],
            pending: BTreeMap::new(),
            revision: 0,
            allocation_cache: RefCell::new(BTreeMap::new()),
        };
        store.reload()?;
        Ok(store)
    }

    pub fn reload(&mut self) -> Result<()> {
        self.check_pending()?;
        let (events, tasks) = self.read_all(&self.pending)?;
        self.events = events;
        self.tasks = tasks;
        self.changed();
        Ok(())
    }

    pub fn create_event(&mut self, document: Document<Event>) -> Result<()> {
        document.facts.validate()?;
        self.apply(Change {
            path: self.new_record_path("events", &document.facts.title, "Event")?,
            before: None,
            after: Some(document.encode()?),
        })
    }

    fn new_record_path(&self, directory: &str, title: &str, fallback: &str) -> Result<PathBuf> {
        let folder = self.root.join(directory);
        validate_folder(&folder)?;
        // Reserve saved files, other filesystem entries, and pending changes,
        // including deletions whose original path must remain available to undo.
        let mut names = BTreeSet::new();
        for entry in fs::read_dir(&folder)? {
            names.insert(entry?.file_name().to_string_lossy().to_lowercase());
        }
        for path in self
            .pending
            .keys()
            .filter(|path| path.parent() == Some(&folder))
        {
            if let Some(name) = path.file_name() {
                names.insert(name.to_string_lossy().to_lowercase());
            }
        }
        let stem = record_filename_stem(title, fallback);
        let mut number = 1u64;
        loop {
            let name = if number == 1 {
                format!("{stem}.md")
            } else {
                format!("{stem} ({number}).md")
            };
            if !names.contains(&name.to_lowercase()) {
                return Ok(folder.join(name));
            }
            number = number
                .checked_add(1)
                .context("Too many records with this title")?;
        }
    }

    pub fn create_task(&mut self, document: Document<Task>) -> Result<()> {
        document.facts.validate()?;
        self.apply(Change {
            path: self.new_record_path("tasks", &document.facts.title, "Task")?,
            before: None,
            after: Some(document.encode()?),
        })
    }

    pub fn update_event(&mut self, path: &Path, document: Document<Event>) -> Result<()> {
        document.facts.validate()?;
        self.apply(Change {
            path: path.into(),
            before: Some(self.known_raw(path)?),
            after: Some(document.encode()?),
        })
    }

    pub fn update_task(&mut self, path: &Path, document: Document<Task>) -> Result<()> {
        document.facts.validate()?;
        self.apply(Change {
            path: path.into(),
            before: Some(self.known_raw(path)?),
            after: Some(document.encode()?),
        })
    }

    pub fn task_forest(&self) -> TaskForest {
        TaskForest::new(&self.tasks).expect("loaded task hierarchy is validated")
    }

    pub fn delete(&mut self, path: &Path) -> Result<()> {
        if let Some(index) = self.tasks.iter().position(|task| task.path == path) {
            let forest = self.task_forest();
            let mut pending = vec![index];
            let mut changes = Vec::new();
            while let Some(index) = pending.pop() {
                pending.extend(&forest.children[index]);
                let path = self.tasks[index].path.clone();
                changes.push(Change {
                    before: Some(self.known_raw(&path)?),
                    path,
                    after: None,
                });
            }
            return self.apply_changes(changes);
        }
        self.apply(Change {
            path: path.into(),
            before: Some(self.known_raw(path)?),
            after: None,
        })
    }

    fn check_task_deletion(&self, path: &Path) -> Result<()> {
        if let Some(index) = self.tasks.iter().position(|task| task.path == path) {
            ensure!(
                self.task_forest().children[index].is_empty(),
                "This group has subtasks. Move or delete them before deleting the group."
            );
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Result<bool> {
        let Some(entry) = self.undo.last() else {
            return Ok(false);
        };
        let inverse: Vec<_> = entry
            .changes
            .iter()
            .rev()
            .map(|change| Change {
                path: change.path.clone(),
                before: change.after.clone(),
                after: change.before.clone(),
            })
            .collect();
        self.commit_with_validation(&inverse, !entry.valid_before)?;
        self.redo.push(self.undo.pop().unwrap());
        Ok(true)
    }

    pub fn redo(&mut self) -> Result<bool> {
        let Some(entry) = self.redo.last() else {
            return Ok(false);
        };
        let changes = entry.changes.clone();
        self.commit_with_validation(&changes, !entry.valid_after)?;
        self.undo.push(self.redo.pop().unwrap());
        Ok(true)
    }

    pub fn allocated(&self, task: &Stored<Task>) -> u32 {
        if task.facts().kind == TaskKind::Group {
            let index = self
                .tasks
                .iter()
                .position(|record| record.path == task.path)
                .unwrap();
            return self.task_forest().summaries(self)[index].allocated;
        }
        if let Some(total) = self.allocation_cache.borrow().get(&task.path) {
            return *total;
        }
        let link = task.link();
        let total = self
            .events
            .iter()
            .filter(|event| event.facts().task.as_ref() == Some(&link))
            .fold(0u32, |total, event| {
                let facts = event.facts();
                let minutes = if facts.is_recurring() {
                    crate::recurrence::Schedule::new(facts)
                        .expect("loaded recurrence is validated")
                        .allocation(facts)
                } else {
                    facts.duration()
                };
                total.saturating_add(minutes)
            });
        self.allocation_cache
            .borrow_mut()
            .insert(task.path.clone(), total);
        total
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.allocation_cache.get_mut().clear();
    }

    pub fn raw(&self, path: &Path) -> Result<String> {
        self.known_raw(path)
    }

    /// Present task names in the editor while retaining stable links on disk.
    pub fn editor_text(&self, path: &Path) -> Result<String> {
        let raw = self.known_raw(path)?;
        if path.parent() == Some(self.root.join("events").as_path())
            && let Ok(mut document) = Document::<Event>::parse(&raw)
            && let Some(task) = self
                .tasks
                .iter()
                .find(|task| document.facts.task.as_ref() == Some(&task.link()))
        {
            document.facts.task = Some(task.facts().title.clone());
            return document.encode();
        }
        if path.parent() == Some(self.root.join("tasks").as_path())
            && let Ok(mut document) = Document::<Task>::parse(&raw)
            && let Some(index) = self
                .tasks
                .iter()
                .position(|task| document.facts.parent.as_ref() == Some(&task.parent_link()))
        {
            document.facts.parent = Some(self.task_label(index));
            return document.encode();
        }
        Ok(raw)
    }

    pub fn task_label(&self, index: usize) -> String {
        let forest = self.task_forest();
        let mut titles = vec![self.tasks[index].facts().title.as_str()];
        let mut parent = forest.parents[index];
        while let Some(index) = parent {
            titles.push(self.tasks[index].facts().title.as_str());
            parent = forest.parents[index];
        }
        titles.reverse();
        titles.join(" / ")
    }

    fn resolve_editor_parent(&self, path: &Path, before: &str, text: String) -> Result<String> {
        let Ok(mut document) = Document::<Task>::parse(&text) else {
            return Ok(text);
        };
        let Some(reference) = &document.facts.parent else {
            return Ok(text);
        };
        let original = Document::<Task>::parse(before)
            .ok()
            .and_then(|doc| doc.facts.parent)
            .filter(|link| link.starts_with("./"))
            .or_else(|| {
                self.tasks
                    .iter()
                    .find(|task| task.path == path)
                    .and_then(|task| task.facts().parent.clone())
            });
        let original_index = self
            .tasks
            .iter()
            .position(|task| original.as_ref() == Some(&task.parent_link()));
        let link = if reference.trim().is_empty() {
            None
        } else if original_index.is_some_and(|index| {
            reference == &self.task_label(index) || reference == &self.tasks[index].facts().title
        }) {
            original
        } else if reference.starts_with("./") {
            Some(reference.clone())
        } else {
            let matches: Vec<_> = self
                .tasks
                .iter()
                .enumerate()
                .filter(|(index, task)| {
                    task.facts().kind == TaskKind::Group
                        && (reference == &task.facts().title
                            || reference == &self.task_label(*index))
                })
                .map(|(_, task)| task)
                .collect();
            match matches.as_slice() {
                [task] => Some(task.parent_link()),
                [] => anyhow::bail!(
                    "No group named {reference:?}. Use its name, project path, or ./<filename>.md."
                ),
                tasks => anyhow::bail!(
                    "Several groups match {reference:?}. Use a specific parent link: {}",
                    tasks
                        .iter()
                        .map(|task| task.parent_link())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        };
        if document.facts.parent == link {
            return Ok(text);
        }
        document.facts.parent = link;
        document.encode()
    }

    fn resolve_editor_task(&self, path: &Path, before: &str, text: String) -> Result<String> {
        if path.parent() == Some(self.root.join("tasks").as_path()) {
            return self.resolve_editor_parent(path, before, text);
        }
        if path.parent() != Some(self.root.join("events").as_path()) {
            return Ok(text);
        }
        let Ok(mut document) = Document::<Event>::parse(&text) else {
            // Leave malformed YAML for the normal contextual validation below.
            return Ok(text);
        };
        let Some(reference) = &document.facts.task else {
            return Ok(text);
        };
        let original_link = Document::<Event>::parse(before)
            .ok()
            .and_then(|doc| doc.facts.task)
            .filter(|link| link.starts_with("../tasks/"))
            .or_else(|| {
                self.events
                    .iter()
                    .find(|event| event.path == path)
                    .and_then(|event| event.facts().task.clone())
            });
        let original_task = self
            .tasks
            .iter()
            .find(|task| original_link.as_ref() == Some(&task.link()));
        let link = if reference.trim().is_empty() {
            None
        } else if original_task.is_some_and(|task| &task.facts().title == reference) {
            // An unchanged name keeps the original link, including duplicate titles.
            original_link
        } else {
            let matches: Vec<_> = self
                .tasks
                .iter()
                .filter(|task| &task.facts().title == reference)
                .collect();
            match matches.as_slice() {
                [task] => Some(task.link()),
                [] if reference.starts_with("../tasks/") => Some(reference.clone()),
                [] => anyhow::bail!(
                    "No task named {reference:?}. Use an exact task title, a ../tasks/<filename>.md link, or clear task to unlink."
                ),
                tasks => anyhow::bail!(
                    "Several tasks are named {reference:?}. Use a specific link: {}",
                    tasks
                        .iter()
                        .map(|task| task.link())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        };
        if link == document.facts.task {
            return Ok(text);
        }
        document.facts.task = link;
        document.encode()
    }

    /// The editor works on a temporary copy. Invalid edits remain pending and
    /// undoable, while the last valid in-memory view stays visible.
    pub fn editor_finished(
        &mut self,
        path: &Path,
        before: String,
        mut after: Option<String>,
    ) -> Result<()> {
        if after.is_none() {
            self.check_task_deletion(path)?;
        }
        if after.as_ref() == Some(&before) {
            return Ok(());
        }
        if after.as_ref() == Some(&self.editor_text(path)?) {
            // Merely viewing the friendly copy must not stage an edit or normalize YAML.
            return Ok(());
        }
        let mut resolution_error = None;
        if let Some(text) = after.take() {
            match self.resolve_editor_task(path, &before, text.clone()) {
                Ok(text) => after = Some(text),
                Err(error) => {
                    after = Some(text);
                    resolution_error = Some(error);
                }
            }
        }
        if after.as_ref() == Some(&before) {
            return Ok(());
        }
        let change = Change {
            path: path.into(),
            before: Some(before),
            after,
        };
        let pending = self.overlay(&change)?;
        let result = match resolution_error {
            Some(error) => Err(error),
            None => self.read_all(&pending),
        };
        let valid_before = self.read_all(&self.pending).is_ok();
        self.pending = pending;
        self.redo.clear();
        self.undo.push(UndoEntry {
            changes: vec![change],
            valid_before,
            valid_after: result.is_ok(),
        });
        let (events, tasks) = result?;
        self.events = events;
        self.tasks = tasks;
        self.changed();
        Ok(())
    }

    pub fn current_config(&self) -> Result<Config> {
        let path = self.root.join("config.yaml");
        let text = match self.pending.get(&path) {
            Some(change) => change.after.clone(),
            None => read_optional(&path)?,
        };
        text.map(|text| Config::parse(&text))
            .unwrap_or_else(|| Ok(Config::default()))
    }

    pub fn set_editor(&mut self, editor: &str) -> Result<()> {
        let mut config = self.current_config()?;
        config.set_editor(editor)?;
        self.set_config(config)
    }

    pub fn set_show_completed(&mut self, show: bool) -> Result<()> {
        let mut config = self.current_config()?;
        config.show_completed = show;
        self.set_config(config)
    }

    fn set_config(&mut self, config: Config) -> Result<()> {
        let path = self.root.join("config.yaml");
        let before = match self.pending.get(&path) {
            Some(change) => change.after.clone(),
            None => read_optional(&path)?,
        };
        self.apply(Change {
            path,
            before,
            after: Some(serde_yaml_ng::to_string(&config)?),
        })
    }

    /// Validate and check every pending path before any writes. Each file is
    /// replaced atomically; a failed save retains the remaining pending edits.
    pub fn save(&mut self) -> Result<()> {
        self.check_pending()?;
        let (events, tasks) = self.read_all(&self.pending)?;
        self.current_config()?;
        let paths: Vec<_> = self.pending.keys().cloned().collect();
        for path in paths {
            let change = &self.pending[&path];
            match &change.after {
                Some(text) => atomic_write(&path, text, change.before.is_none())?,
                None => fs::remove_file(&path)?,
            }
            self.pending.remove(&path);
        }
        self.events = events;
        self.tasks = tasks;
        self.changed();
        Ok(())
    }

    /// Pending file differences, not undo history or unsubmitted form input.
    pub fn has_unsaved_changes(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    fn known_raw(&self, path: &Path) -> Result<String> {
        if let Some(change) = self.pending.get(path) {
            return change
                .after
                .clone()
                .context("File has been deleted in this session");
        }
        self.events
            .iter()
            .find(|record| record.path == path)
            .map(|record| record.raw.clone())
            .or_else(|| {
                self.tasks
                    .iter()
                    .find(|record| record.path == path)
                    .map(|record| record.raw.clone())
            })
            .context("File is no longer loaded; press r to reload")
    }

    fn apply(&mut self, change: Change) -> Result<()> {
        self.apply_changes(vec![change])
    }

    fn apply_changes(&mut self, changes: Vec<Change>) -> Result<()> {
        let valid_before = self.read_all(&self.pending).is_ok();
        self.commit_with_validation(&changes, false)?;
        let changes: Vec<_> = changes
            .into_iter()
            .filter(|change| change.before != change.after)
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        self.redo.clear();
        self.undo.push(UndoEntry {
            changes,
            valid_before,
            valid_after: true,
        });
        Ok(())
    }

    fn commit_with_validation(&mut self, changes: &[Change], allow_invalid: bool) -> Result<()> {
        self.check_pending()?;
        let mut pending = self.pending.clone();
        for change in changes {
            pending = self.overlay_on(pending, change)?;
        }
        // Ordinary edits must validate. Undo/redo can revisit a previously accepted
        // invalid editor draft, keeping the last valid view until it is fixed.
        let loaded = match self.read_all(&pending) {
            Ok(records) => Some(records),
            Err(_) if allow_invalid => None,
            Err(error) => return Err(error),
        };
        for change in changes {
            if change.path == self.root.join("config.yaml")
                && let Some(text) = &change.after
            {
                Config::parse(text)?;
            }
        }
        self.pending = pending;
        if let Some((events, tasks)) = loaded {
            self.events = events;
            self.tasks = tasks;
        }
        self.changed();
        Ok(())
    }

    fn check_pending(&self) -> Result<()> {
        for change in self.pending.values() {
            ensure!(
                read_optional(&change.path)? == change.before,
                "{} changed outside Callen; save will not overwrite external changes.",
                change.path.display()
            );
        }
        Ok(())
    }

    fn overlay(&self, change: &Change) -> Result<BTreeMap<PathBuf, Change>> {
        self.check_pending()?;
        self.overlay_on(self.pending.clone(), change)
    }

    fn overlay_on(
        &self,
        mut pending: BTreeMap<PathBuf, Change>,
        change: &Change,
    ) -> Result<BTreeMap<PathBuf, Change>> {
        let current = match pending.get(&change.path) {
            Some(pending) => pending.after.clone(),
            None => read_optional(&change.path)?,
        };
        ensure!(
            current == change.before,
            "{} changed outside Callen; press r to reload before editing. Undo/redo will not overwrite external changes.",
            change.path.display()
        );
        let before = pending
            .get(&change.path)
            .map(|c| c.before.clone())
            .unwrap_or_else(|| change.before.clone());
        if before == change.after {
            pending.remove(&change.path);
        } else {
            pending.insert(
                change.path.clone(),
                Change {
                    path: change.path.clone(),
                    before,
                    after: change.after.clone(),
                },
            );
        }
        Ok(pending)
    }

    #[allow(clippy::type_complexity)]
    fn read_all(
        &self,
        changes: &BTreeMap<PathBuf, Change>,
    ) -> Result<(Vec<Stored<Event>>, Vec<Stored<Task>>)> {
        let mut events = read_folder(&self.root.join("events"), changes, Event::validate)?;
        let mut tasks = read_folder(&self.root.join("tasks"), changes, Task::validate)?;
        events.sort_by(|a, b| {
            (a.facts().date, a.facts().start, &a.path).cmp(&(
                b.facts().date,
                b.facts().start,
                &b.path,
            ))
        });
        let forest = TaskForest::new(&tasks)?;
        let deadlines: BTreeMap<_, _> = tasks
            .iter()
            .enumerate()
            .map(|(index, task)| (task.path.clone(), forest.deadlines[index]))
            .collect();
        let links: BTreeMap<_, _> = tasks
            .iter()
            .map(|task| (task.link(), task.facts().kind))
            .collect();
        for event in &events {
            if let Some(link) = &event.facts().task {
                ensure!(
                    links.get(link) != Some(&TaskKind::Group),
                    "Event {:?} links to a group; choose an individual task",
                    event.facts().title
                );
            }
        }
        tasks.sort_by(|a, b| {
            (
                deadlines[&a.path].unwrap_or(chrono::NaiveDate::MAX),
                &a.facts().title,
                &a.path,
            )
                .cmp(&(
                    deadlines[&b.path].unwrap_or(chrono::NaiveDate::MAX),
                    &b.facts().title,
                    &b.path,
                ))
        });
        Ok((events, tasks))
    }
}

fn record_filename_stem(title: &str, fallback: &str) -> String {
    // Keep readable Unicode and spaces, avoiding path separators, control
    // characters, filesystem restrictions, and Obsidian link delimiters.
    let cleaned: String = title
        .chars()
        .map(|character| {
            if character.is_control() || "<>:\"/\\|?*#[]^".contains(character) {
                '-'
            } else {
                character
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut stem = String::new();
    for character in cleaned.trim_matches(['.', ' ']).chars() {
        // Leave room for the extension and duplicate suffix on common filesystems.
        if stem.len() + character.len_utf8() > 190 {
            break;
        }
        stem.push(character);
    }
    let mut stem = stem.trim_end_matches(['.', ' ']).to_owned();
    if stem.is_empty() {
        stem = fallback.into();
    }
    let device = stem.split('.').next().unwrap().to_ascii_uppercase();
    if matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (device.len() == 4
            && (device.starts_with("COM") || device.starts_with("LPT"))
            && matches!(device.as_bytes()[3], b'1'..=b'9'))
    {
        stem.insert(0, '_');
    }
    stem
}

fn read_folder<T: DeserializeOwned>(
    folder: &Path,
    changes: &BTreeMap<PathBuf, Change>,
    validate: fn(&T) -> Result<()>,
) -> Result<Vec<Stored<T>>> {
    validate_folder(folder)?;
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "md") {
            ensure!(
                entry.file_type()?.is_file(),
                "Expected a regular Markdown file: {}",
                path.display()
            );
            paths.push(path);
        }
    }
    for change in changes
        .values()
        .filter(|c| c.path.parent() == Some(folder) && c.after.is_some())
    {
        if !paths.contains(&change.path) {
            paths.push(change.path.clone());
        }
    }
    paths.sort();
    let mut records = Vec::new();
    for path in paths {
        let raw = if let Some(change) = changes.get(&path) {
            let Some(raw) = &change.after else {
                continue;
            };
            raw.clone()
        } else {
            fs::read_to_string(&path).with_context(|| format!("Reading {}", path.display()))?
        };
        let document = Document::<T>::parse(&raw)
            .and_then(|doc| {
                validate(&doc.facts)?;
                Ok(doc)
            })
            .with_context(|| format!("Invalid file: {}", path.display()))?;
        records.push(Stored {
            path,
            document,
            raw,
        });
    }
    Ok(records)
}

fn validate_folder(folder: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(folder)?.is_dir(),
        "Expected a regular record directory, not a symlink: {}",
        folder.display()
    );
    Ok(())
}

fn read_optional(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => ensure!(
            metadata.is_file(),
            "Refusing to modify a non-regular file: {}",
            path.display()
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    }
    Ok(Some(fs::read_to_string(path)?))
}

fn atomic_write(path: &Path, text: &str, new: bool) -> Result<()> {
    let mut file = NamedTempFile::new_in(path.parent().context("File has no parent directory")?)?;
    if !new {
        file.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
    }
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    if new {
        file.persist_noclobber(path)?;
    } else {
        file.persist(path)?;
    }
    Ok(())
}
