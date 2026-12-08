//! Single-line, grapheme-aware Vim input shared by every text field.

mod objects;

use crate::clipboard::Clipboard;
use anyhow::{Context, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use objects::text_object;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EditMode {
    #[default]
    Insert,
    Normal,
    Visual,
    Replace,
}

impl EditMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Insert => "INSERT",
            Self::Normal => "NORMAL",
            Self::Visual => "VISUAL",
            Self::Replace => "REPLACE",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    value: String,
    cursor: usize,
}

#[derive(Clone, Copy, Debug)]
enum Pending {
    Operator {
        key: char,
        count: usize,
    },
    TextObject {
        operator: Option<char>,
        around: bool,
        count: usize,
    },
    Find {
        operator: Option<char>,
        backwards: bool,
        till: bool,
        count: usize,
    },
}

#[derive(Clone, Copy, Debug)]
struct Find {
    character: char,
    backwards: bool,
    till: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Editor {
    pub mode: EditMode,
    cursor: Option<usize>,
    anchor: Option<usize>,
    pending: Option<Pending>,
    count: Option<usize>,
    last_find: Option<Find>,
    pub(crate) register: String,
    yanked: Option<String>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    insert_start: Option<Snapshot>,
}

impl Editor {
    /// Field navigation must not steal a pending object or character-search key.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some() || self.count.is_some()
    }

    pub fn cursor(&self, value: &str) -> usize {
        let len = value.graphemes(true).count();
        self.cursor
            .unwrap_or(len)
            .min(if self.mode == EditMode::Insert {
                len
            } else {
                len.saturating_sub(1)
            })
    }

    pub fn byte_cursor(&self, value: &str) -> usize {
        byte_at(value, self.cursor(value))
    }

    pub fn selection(&self, value: &str) -> Option<std::ops::Range<usize>> {
        let anchor = self.anchor?;
        let cursor = self.cursor(value);
        Some(anchor.min(cursor)..(anchor.max(cursor) + 1).min(value.graphemes(true).count()))
    }

    fn snapshot(&self, value: &str) -> Snapshot {
        Snapshot {
            value: value.to_owned(),
            cursor: self.cursor(value),
        }
    }

    fn record(&mut self, before: Snapshot, value: &str) {
        if before.value != value {
            self.undo.push(before);
            self.redo.clear();
        }
    }

    pub fn finish_insert(&mut self, value: &str) {
        if let Some(before) = self.insert_start.take() {
            self.record(before, value);
        }
    }

    /// Returns true only when Escape in Normal mode should dismiss the prompt.
    pub fn escape(&mut self, value: &str) -> bool {
        if self.mode == EditMode::Normal {
            let pending = self.pending.take().is_some() | self.count.take().is_some();
            return !pending;
        }
        let cursor = self.cursor(value);
        self.finish_insert(value);
        if self.mode == EditMode::Insert {
            self.cursor = Some(cursor.saturating_sub(1));
        }
        self.mode = EditMode::Normal;
        self.anchor = None;
        self.pending = None;
        self.count = None;
        false
    }

    pub fn switch_mode(&mut self, mode: EditMode) {
        self.mode = if mode == EditMode::Insert {
            mode
        } else {
            EditMode::Normal
        };
        self.anchor = None;
        self.pending = None;
        self.count = None;
    }

    fn insert_mode(&mut self, value: &str, cursor: usize) {
        self.cursor = Some(cursor);
        self.mode = EditMode::Insert;
        self.anchor = None;
        // A change operator has already captured the original text.
        if self.insert_start.is_none() {
            self.insert_start = Some(self.snapshot(value));
        }
    }

    /// Native clipboard access is injected, keeping editing and tests independent
    /// of the window system. A failed read never pastes a stale local register.
    pub fn input_with_clipboard(
        &mut self,
        value: &mut String,
        key: KeyEvent,
        clipboard: &mut dyn Clipboard,
    ) -> Result<()> {
        if matches!(self.mode, EditMode::Normal | EditMode::Visual)
            && self.pending.is_none()
            && matches!(key.code, KeyCode::Char('p' | 'P'))
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            let text = clipboard.get_text().context("Paste failed")?;
            // Forms are single-line. Never insert terminal control sequences or
            // interpret pasted newlines as keys (especially Enter).
            self.register = text
                .replace("\r\n", "\n")
                .chars()
                .filter_map(|ch| match ch {
                    '\r' | '\n' | '\t' => Some(' '),
                    ch if ch.is_control() => None,
                    ch => Some(ch),
                })
                .collect();
        }
        self.input(value, key);
        if let Some(text) = self.yanked.take() {
            clipboard.set_text(text).context("Yank failed")?;
        }
        Ok(())
    }

    pub fn input(&mut self, value: &mut String, key: KeyEvent) {
        self.yanked = None;
        let cursor = self.cursor(value);
        self.cursor = Some(cursor);
        let len = value.graphemes(true).count();
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('r') if self.mode == EditMode::Normal => {
                    if let Some(next) = self.redo.pop() {
                        self.undo.push(self.snapshot(value));
                        *value = next.value;
                        self.cursor = Some(next.cursor);
                    }
                }
                KeyCode::Char('u' | 'k' | 'w') if self.mode == EditMode::Insert => {
                    self.begin_insert(value);
                    let (start, end) = match key.code {
                        KeyCode::Char('u') => (0, len),
                        KeyCode::Char('k') => (cursor, len),
                        _ => (motion(value, cursor, 'b', 1).unwrap().0, cursor),
                    };
                    value.replace_range(byte_at(value, start)..byte_at(value, end), "");
                    self.cursor = Some(start);
                }
                _ => (),
            }
            return;
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            return;
        }
        if self.mode == EditMode::Insert {
            match key.code {
                KeyCode::Left => self.cursor = Some(cursor.saturating_sub(1)),
                KeyCode::Right => self.cursor = Some((cursor + 1).min(len)),
                KeyCode::Home => self.cursor = Some(0),
                KeyCode::End => self.cursor = Some(len),
                KeyCode::Backspace if cursor > 0 => {
                    self.begin_insert(value);
                    value.replace_range(byte_at(value, cursor - 1)..byte_at(value, cursor), "");
                    self.cursor = Some(cursor - 1);
                }
                KeyCode::Delete if cursor < len => {
                    self.begin_insert(value);
                    value.replace_range(byte_at(value, cursor)..byte_at(value, cursor + 1), "");
                }
                KeyCode::Char(c) if !c.is_control() => {
                    self.begin_insert(value);
                    let byte = byte_at(value, cursor);
                    value.insert(byte, c);
                    // Combining marks can merge with the preceding grapheme.
                    self.cursor = Some(value[..byte + c.len_utf8()].graphemes(true).count());
                }
                _ => (),
            }
            return;
        }
        if self.mode == EditMode::Replace {
            let before = self.snapshot(value);
            if let KeyCode::Char(c) = key.code
                && cursor < len
                && !c.is_control()
            {
                value.replace_range(
                    byte_at(value, cursor)..byte_at(value, cursor + 1),
                    &c.to_string(),
                );
            }
            self.mode = EditMode::Normal;
            self.record(before, value);
            return;
        }
        let command = match key.code {
            KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::SHIFT) => 'P',
            KeyCode::Char(c) => c,
            KeyCode::Left => 'h',
            KeyCode::Right => 'l',
            KeyCode::Home => '0',
            KeyCode::End => '$',
            KeyCode::Delete => 'x',
            _ => return,
        };
        match self.pending {
            Some(Pending::TextObject {
                operator,
                around,
                count,
            }) => {
                self.pending = None;
                if let Some(range) = text_object(value, cursor, command, around, count) {
                    if let Some(operator) = operator {
                        self.operate(value, operator, range.start, range.end);
                    } else if !range.is_empty() {
                        self.anchor = Some(range.start);
                        self.cursor = Some(range.end - 1);
                    }
                }
                return;
            }
            Some(Pending::Find {
                operator,
                backwards,
                till,
                count,
            }) => {
                self.pending = None;
                let KeyCode::Char(character) = key.code else {
                    return;
                };
                let find = Find {
                    character,
                    backwards,
                    till,
                };
                self.last_find = Some(find);
                if let Some(target) = find_character(value, cursor, find, count, false) {
                    self.apply_motion(value, operator, target, true);
                }
                return;
            }
            _ => (),
        }
        if command.is_ascii_digit() && (command != '0' || self.count.is_some()) {
            self.count = Some(
                (self.count.unwrap_or(0) * 10 + command.to_digit(10).unwrap() as usize).min(9999),
            );
            return;
        }
        let count = self.count.take().unwrap_or(1);
        if let Some(Pending::Operator {
            key: operator,
            count: prefix_count,
        }) = self.pending.take()
        {
            let count = count.saturating_mul(prefix_count).min(9999);
            if matches!(command, 'i' | 'a') {
                self.pending = Some(Pending::TextObject {
                    operator: Some(operator),
                    around: command == 'a',
                    count,
                });
                return;
            }
            if self.start_find(value, Some(operator), command, count) {
                return;
            }
            let range = if operator == command {
                Some((0, len))
            } else if operator == 'c' && matches!(command, 'w' | 'W') && !is_space(value, cursor) {
                Some((
                    cursor,
                    change_word_end(value, cursor, count, command == 'W'),
                ))
            } else {
                motion(value, cursor, command, count).map(|(target, inclusive)| {
                    (
                        cursor.min(target),
                        (cursor.max(target) + usize::from(inclusive)).min(len),
                    )
                })
            };
            if let Some((start, end)) = range {
                self.operate(value, operator, start, end);
            }
            return;
        }
        if self.start_find(value, None, command, count) {
            return;
        }
        if let Some((target, _)) = motion(value, cursor, command, count) {
            self.cursor = Some(target.min(len.saturating_sub(1)));
            return;
        }
        if self.mode == EditMode::Visual {
            if matches!(command, 'i' | 'a') {
                self.pending = Some(Pending::TextObject {
                    operator: None,
                    around: command == 'a',
                    count,
                });
                return;
            }
            if matches!(command, 'd' | 'c' | 'y' | 'x') {
                let range = self.selection(value).unwrap();
                self.operate(
                    value,
                    if command == 'x' { 'd' } else { command },
                    range.start,
                    range.end,
                );
            } else if matches!(command, 'p' | 'P') {
                self.paste(value, command, count);
            } else if command == 'v' {
                self.mode = EditMode::Normal;
                self.anchor = None;
            }
            return;
        }
        match command {
            'i' => self.insert_mode(value, cursor),
            'a' => self.insert_mode(value, (cursor + 1).min(len)),
            'I' => self.insert_mode(value, first_char(value)),
            'A' => self.insert_mode(value, len),
            'v' => {
                self.mode = EditMode::Visual;
                self.anchor = Some(cursor);
            }
            'V' => {
                self.mode = EditMode::Visual;
                self.anchor = Some(0);
                self.cursor = Some(len.saturating_sub(1));
            }
            'r' => self.mode = EditMode::Replace,
            'd' | 'c' | 'y' => {
                self.pending = Some(Pending::Operator {
                    key: command,
                    count,
                });
            }
            'x' | 's' => self.operate(
                value,
                if command == 'x' { 'd' } else { 'c' },
                cursor,
                (cursor + count).min(len),
            ),
            'X' => self.operate(value, 'd', cursor.saturating_sub(count), cursor),
            'D' | 'C' => self.operate(value, if command == 'D' { 'd' } else { 'c' }, cursor, len),
            'S' => self.operate(value, 'c', 0, len),
            'p' | 'P' => self.paste(value, command, count),
            'u' => {
                for _ in 0..count {
                    if let Some(previous) = self.undo.pop() {
                        self.redo.push(self.snapshot(value));
                        *value = previous.value;
                        self.cursor = Some(previous.cursor);
                    }
                }
            }
            _ => (),
        }
    }

    fn paste(&mut self, value: &mut String, command: char, count: usize) {
        if self.register.is_empty() {
            return;
        }
        let before = self.snapshot(value);
        let cursor = self.cursor(value);
        let range = self.selection(value).unwrap_or_else(|| {
            let at = if command == 'p' {
                (cursor + 1).min(value.graphemes(true).count())
            } else {
                cursor
            };
            at..at
        });
        let text = self.register.repeat(count);
        let start = byte_at(value, range.start);
        value.replace_range(start..byte_at(value, range.end), &text);
        self.cursor = Some(
            value[..start + text.len()]
                .graphemes(true)
                .count()
                .saturating_sub(1),
        );
        self.mode = EditMode::Normal;
        self.anchor = None;
        self.record(before, value);
    }

    fn apply_motion(
        &mut self,
        value: &mut String,
        operator: Option<char>,
        target: usize,
        inclusive: bool,
    ) {
        let cursor = self.cursor(value);
        if let Some(operator) = operator {
            let len = value.graphemes(true).count();
            self.operate(
                value,
                operator,
                cursor.min(target),
                (cursor.max(target) + usize::from(inclusive)).min(len),
            );
        } else {
            self.cursor = Some(target);
        }
    }

    fn start_find(
        &mut self,
        value: &mut String,
        operator: Option<char>,
        command: char,
        count: usize,
    ) -> bool {
        match command {
            'f' | 'F' | 't' | 'T' => {
                self.pending = Some(Pending::Find {
                    operator,
                    backwards: matches!(command, 'F' | 'T'),
                    till: matches!(command, 't' | 'T'),
                    count,
                });
            }
            ';' | ',' => {
                if let Some(mut find) = self.last_find {
                    if command == ',' {
                        find.backwards = !find.backwards;
                    }
                    if let Some(target) =
                        find_character(value, self.cursor(value), find, count, true)
                    {
                        self.apply_motion(value, operator, target, true);
                    }
                }
            }
            _ => return false,
        }
        true
    }

    fn begin_insert(&mut self, value: &str) {
        if self.insert_start.is_none() {
            self.insert_start = Some(self.snapshot(value));
        }
    }

    fn operate(&mut self, value: &mut String, operator: char, start: usize, end: usize) {
        if start == end && operator != 'c' {
            return;
        }
        let before = self.snapshot(value);
        let range = byte_at(value, start)..byte_at(value, end);
        if !range.is_empty() {
            self.register = value[range.clone()].to_owned();
            if operator == 'y' {
                self.yanked = Some(self.register.clone());
            }
        }
        self.mode = EditMode::Normal;
        self.anchor = None;
        self.cursor = Some(start);
        if operator != 'y' {
            value.replace_range(range, "");
            if operator == 'c' {
                self.insert_start = Some(before);
                self.insert_mode(value, start);
            } else {
                self.record(before, value);
            }
        }
    }
}

fn byte_at(value: &str, index: usize) -> usize {
    value
        .grapheme_indices(true)
        .nth(index)
        .map_or(value.len(), |(byte, _)| byte)
}

fn first_char(value: &str) -> usize {
    value
        .graphemes(true)
        .position(|g| !g.chars().all(char::is_whitespace))
        .unwrap_or(0)
}

fn is_space(value: &str, index: usize) -> bool {
    value
        .graphemes(true)
        .nth(index)
        .is_none_or(|g| g.chars().all(char::is_whitespace))
}

fn word_class(grapheme: &str, wide: bool) -> u8 {
    if grapheme.chars().all(char::is_whitespace) {
        0
    } else if wide || grapheme.chars().any(|c| c.is_alphanumeric() || c == '_') {
        1
    } else {
        2
    }
}

// Unlike `e`, `cw` includes the current word even when it is one character long.
fn change_word_end(value: &str, mut cursor: usize, count: usize, wide: bool) -> usize {
    let graphemes: Vec<_> = value.graphemes(true).collect();
    for index in 0..count {
        if index > 0 {
            while cursor < graphemes.len() && word_class(graphemes[cursor], wide) == 0 {
                cursor += 1;
            }
        }
        if cursor == graphemes.len() {
            break;
        }
        let class = word_class(graphemes[cursor], wide);
        while cursor < graphemes.len() && word_class(graphemes[cursor], wide) == class {
            cursor += 1;
        }
    }
    cursor
}

fn find_character(
    value: &str,
    cursor: usize,
    find: Find,
    count: usize,
    repeat: bool,
) -> Option<usize> {
    let text: Vec<_> = value.graphemes(true).collect();
    let matches = |at: &usize| {
        text[*at].starts_with(find.character) && !(repeat && find.till && cursor.abs_diff(*at) == 1)
    };
    let at = if find.backwards {
        (0..cursor).rev().filter(matches).nth(count - 1)?
    } else {
        (cursor.saturating_add(1)..text.len())
            .filter(matches)
            .nth(count - 1)?
    };
    Some(if find.till {
        if find.backwards { at + 1 } else { at - 1 }
    } else {
        at
    })
}

fn matching_pair(text: &[&str], cursor: usize) -> Option<usize> {
    let at =
        (cursor..text.len()).find(|at| matches!(text[*at], "(" | ")" | "[" | "]" | "{" | "}"))?;
    let (open, close, backwards) = match text[at] {
        "(" => ("(", ")", false),
        ")" => ("(", ")", true),
        "[" => ("[", "]", false),
        "]" => ("[", "]", true),
        "{" => ("{", "}", false),
        "}" => ("{", "}", true),
        _ => unreachable!(),
    };
    let positions: Box<dyn Iterator<Item = usize>> = if backwards {
        Box::new((0..at).rev())
    } else {
        Box::new(at + 1..text.len())
    };
    let mut depth = 1;
    for index in positions {
        if text[index] == if backwards { close } else { open } {
            depth += 1;
        }
        if text[index] == if backwards { open } else { close } {
            depth -= 1;
        }
        if depth == 0 {
            return Some(index);
        }
    }
    None
}

/// Returns the target and whether an operator includes the target grapheme.
fn motion(value: &str, mut cursor: usize, key: char, count: usize) -> Option<(usize, bool)> {
    let graphemes: Vec<_> = value.graphemes(true).collect();
    let len = graphemes.len();
    let class = |index: usize| -> u8 {
        graphemes
            .get(index)
            .map_or(0, |g| word_class(g, key.is_ascii_uppercase()))
    };
    let inclusive = matches!(key, 'e' | 'E' | '$' | '%');
    match key {
        'h' => cursor = cursor.saturating_sub(count),
        'l' => cursor = cursor.saturating_add(count).min(len),
        '0' => cursor = 0,
        '^' | '_' => cursor = first_char(value),
        '$' => cursor = len.saturating_sub(1),
        '%' => cursor = matching_pair(&graphemes, cursor)?,
        'w' | 'W' | 'b' | 'B' | 'e' | 'E' => {
            for _ in 0..count {
                match key {
                    'w' | 'W' => {
                        let current = class(cursor);
                        while cursor < len && class(cursor) == current {
                            cursor += 1;
                        }
                        while cursor < len && class(cursor) == 0 {
                            cursor += 1;
                        }
                    }
                    'b' | 'B' => {
                        cursor = cursor.saturating_sub(1);
                        while cursor > 0 && class(cursor) == 0 {
                            cursor -= 1;
                        }
                        let current = class(cursor);
                        while cursor > 0 && class(cursor - 1) == current {
                            cursor -= 1;
                        }
                    }
                    _ => {
                        cursor = (cursor + 1).min(len.saturating_sub(1));
                        while cursor < len.saturating_sub(1) && class(cursor) == 0 {
                            cursor += 1;
                        }
                        let current = class(cursor);
                        while cursor + 1 < len && class(cursor + 1) == current {
                            cursor += 1;
                        }
                    }
                }
            }
        }
        _ => return None,
    }
    Some((cursor, inclusive))
}
