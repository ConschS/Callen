//! Vim text objects over grapheme indices, shared by operators and Visual mode.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::word_class;

pub(super) fn text_object(
    value: &str,
    cursor: usize,
    key: char,
    around: bool,
    count: usize,
) -> Option<Range<usize>> {
    let text: Vec<_> = value.graphemes(true).collect();
    if cursor >= text.len() {
        return None;
    }
    match key {
        'w' | 'W' => Some(word(&text, cursor, around, count, key == 'W')),
        '\'' | '"' | '`' => quoted(&text, cursor, key, around, count),
        '(' | ')' | 'b' => paired(&text, cursor, "(", ")", around, count),
        '[' | ']' => paired(&text, cursor, "[", "]", around, count),
        '{' | '}' | 'B' => paired(&text, cursor, "{", "}", around, count),
        '<' | '>' => paired(&text, cursor, "<", ">", around, count),
        _ => None,
    }
}

fn word(text: &[&str], cursor: usize, around: bool, count: usize, wide: bool) -> Range<usize> {
    let class = |at| word_class(text[at], wide);
    let mut start = cursor;
    let initial = class(cursor);
    while start > 0 && class(start - 1) == initial {
        start -= 1;
    }
    let mut end = cursor + 1;
    while end < text.len() && class(end) == initial {
        end += 1;
    }
    if !around {
        // Inner counts include alternating word/punctuation/whitespace runs:
        // `d2iw` removes one word and the following whitespace, not two words.
        for _ in 1..count {
            if end == text.len() {
                break;
            }
            let next = class(end);
            while end < text.len() && class(end) == next {
                end += 1;
            }
        }
    } else {
        if initial == 0 && end < text.len() {
            let next = class(end);
            while end < text.len() && class(end) == next {
                end += 1;
            }
        }
        for _ in 1..count {
            while end < text.len() && class(end) == 0 {
                end += 1;
            }
            if end == text.len() {
                break;
            }
            let next = class(end);
            while end < text.len() && class(end) == next {
                end += 1;
            }
        }
        if initial != 0 {
            let before_space = end;
            while end < text.len() && class(end) == 0 {
                end += 1;
            }
            if end == before_space {
                while start > 0 && class(start - 1) == 0 {
                    start -= 1;
                }
            }
        }
    }
    start..end
}

fn escaped(text: &[&str], at: usize) -> bool {
    text[..at].iter().rev().take_while(|g| **g == "\\").count() % 2 == 1
}

fn quoted(
    text: &[&str],
    cursor: usize,
    quote: char,
    around: bool,
    count: usize,
) -> Option<Range<usize>> {
    let quote = quote.to_string();
    let positions: Vec<_> = text
        .iter()
        .enumerate()
        .filter(|(at, g)| **g == quote && !escaped(text, *at))
        .map(|(at, _)| at)
        .collect();
    let pairs: Vec<_> = positions
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| (pair[0], pair[1]))
        .collect();
    let (open, close) = pairs
        .iter()
        .find(|(open, close)| *open <= cursor && cursor <= *close)
        .or_else(|| pairs.iter().find(|(open, _)| *open >= cursor))
        .copied()?;
    if !around {
        return Some(if count > 1 {
            open..close + 1
        } else {
            open + 1..close
        });
    }
    let mut start = open;
    let mut end = close + 1;
    while end < text.len() && word_class(text[end], true) == 0 {
        end += 1;
    }
    if end == close + 1 {
        while start > 0 && word_class(text[start - 1], true) == 0 {
            start -= 1;
        }
    }
    Some(start..end)
}

fn paired(
    text: &[&str],
    cursor: usize,
    open: &str,
    close: &str,
    around: bool,
    count: usize,
) -> Option<Range<usize>> {
    let mut stack = Vec::new();
    let mut pairs = Vec::new();
    for (at, grapheme) in text.iter().enumerate() {
        if escaped(text, at) {
            continue;
        }
        if *grapheme == open {
            stack.push(at);
        } else if *grapheme == close
            && let Some(start) = stack.pop()
        {
            pairs.push((start, at));
        }
    }
    let mut enclosing: Vec<_> = pairs
        .iter()
        .copied()
        .filter(|(start, end)| *start <= cursor && cursor <= *end)
        .collect();
    if enclosing.is_empty() {
        // Vim also finds the next pair to the right on the same line.
        let next = pairs
            .iter()
            .filter(|(start, _)| *start >= cursor)
            .min_by_key(|(start, _)| start)?;
        enclosing = pairs
            .iter()
            .copied()
            .filter(|(start, end)| start <= &next.0 && end >= &next.1)
            .collect();
    }
    enclosing.sort_by_key(|(start, end)| end - start);
    let (start, end) = *enclosing.get(count - 1)?;
    Some(if around {
        start..end + 1
    } else {
        start + 1..end
    })
}
