//! Derived hierarchy, inherited deadlines and budgets. Files retain their identity.

use std::{collections::BTreeMap, path::PathBuf};

use anyhow::{Result, ensure};
use chrono::NaiveDate;

use crate::{
    model::{Task, TaskKind},
    storage::{Store, Stored},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskSummary {
    pub minutes: u32,
    pub allocated: u32,
    pub unblocked: u32,
    pub completed: bool,
    pub steps: usize,
    pub completed_steps: usize,
}

pub struct TaskForest {
    pub parents: Vec<Option<usize>>,
    pub children: Vec<Vec<usize>>,
    pub roots: Vec<usize>,
    pub deadlines: Vec<Option<NaiveDate>>,
    pub orphans: Vec<bool>,
    order: Vec<usize>,
}

impl TaskForest {
    pub fn new(tasks: &[Stored<Task>]) -> Result<Self> {
        let paths: BTreeMap<_, _> = tasks
            .iter()
            .enumerate()
            .map(|(index, task)| (task.path.clone(), index))
            .collect();
        let mut parents = vec![None; tasks.len()];
        let mut children = vec![Vec::new(); tasks.len()];
        let mut roots = Vec::new();
        let mut orphans = vec![false; tasks.len()];
        for (index, task) in tasks.iter().enumerate() {
            if let Some(reference) = &task.facts().parent {
                let path: PathBuf = task
                    .path
                    .parent()
                    .unwrap()
                    .join(reference.trim_start_matches("./"));
                if let Some(&parent) = paths.get(&path) {
                    ensure!(
                        parent != index,
                        "Task {:?} cannot be its own parent",
                        task.facts().title
                    );
                    ensure!(
                        tasks[parent].facts().kind == TaskKind::Group,
                        "Parent {:?} must be a group",
                        tasks[parent].facts().title
                    );
                    parents[index] = Some(parent);
                    children[parent].push(index);
                } else {
                    orphans[index] = true;
                }
            }
            if parents[index].is_none() {
                roots.push(index);
            }
        }
        // Iterative traversal supports deep hierarchies without recursive stack growth.
        let mut order = Vec::new();
        let mut pending = roots.clone();
        while let Some(index) = pending.pop() {
            order.push(index);
            pending.extend(children[index].iter().copied());
        }
        ensure!(order.len() == tasks.len(), "Task parents contain a cycle");
        let mut deadlines = vec![None; tasks.len()];
        for &index in &order {
            deadlines[index] = tasks[index]
                .facts()
                .deadline
                .or_else(|| parents[index].and_then(|parent| deadlines[parent]));
        }
        let sort = |indices: &mut Vec<usize>| {
            indices.sort_by(|&a, &b| {
                (
                    deadlines[a].unwrap_or(NaiveDate::MAX),
                    &tasks[a].facts().title,
                    &tasks[a].path,
                )
                    .cmp(&(
                        deadlines[b].unwrap_or(NaiveDate::MAX),
                        &tasks[b].facts().title,
                        &tasks[b].path,
                    ))
            })
        };
        sort(&mut roots);
        for siblings in &mut children {
            sort(siblings);
        }
        Ok(Self {
            parents,
            children,
            roots,
            deadlines,
            orphans,
            order,
        })
    }

    pub fn summaries(&self, store: &Store) -> Vec<TaskSummary> {
        let mut summaries = vec![TaskSummary::default(); store.tasks.len()];
        for &index in self.order.iter().rev() {
            let task = &store.tasks[index];
            let facts = task.facts();
            summaries[index] = if facts.kind == TaskKind::Task {
                let allocated = store.allocated(task);
                TaskSummary {
                    minutes: facts.minutes,
                    allocated,
                    unblocked: facts.unblocked(allocated),
                    completed: facts.completed,
                    steps: 1,
                    completed_steps: usize::from(facts.completed),
                }
            } else {
                let mut total = TaskSummary {
                    completed: !self.children[index].is_empty(),
                    ..Default::default()
                };
                for &child in &self.children[index] {
                    let summary = summaries[child];
                    total.minutes = total.minutes.saturating_add(summary.minutes);
                    total.allocated = total.allocated.saturating_add(summary.allocated);
                    total.unblocked = total.unblocked.saturating_add(summary.unblocked);
                    total.steps += summary.steps;
                    total.completed_steps += summary.completed_steps;
                    total.completed &= summary.completed;
                }
                total
            };
        }
        summaries
    }
}
