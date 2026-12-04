//! The filter field, the expression in Preferences, and the order of the list.
//!
//! All three started life in JavaScript and keep its semantics, because users
//! have typed expressions against it: `test/fixtures/javascript.json` holds
//! JavaScriptCore's own answers.

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::{options::CollatorOptions, CollatorBorrowed};
use regress::{Flags, Regex};

use super::process::ProcessInfo;

/// `String.prototype.trim`: Unicode white space, plus the byte order mark,
/// minus NEXT LINE.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}'))
}

/// What the filter field looks for: case-insensitive, without its edge spaces.
pub fn needle(text: &str) -> String {
    js_trim(text).to_lowercase()
}

pub fn matches_needle(needle: &str, process: &ProcessInfo) -> bool {
    needle.is_empty()
        || process.name.to_lowercase().contains(needle)
        || process.cmd.to_lowercase().contains(needle)
}

/// The expression from Preferences: `new RegExp(source.trim(), 'i')`.
pub struct Prefilter(Regex);

/// Far beyond any real expression, and small enough for the recursive parser
/// to stay away from the end of its stack.
const MAX_GROUPS: usize = 200;
const MAX_LENGTH: usize = 4096;

impl Prefilter {
    /// `None` when the expression is empty, the reason when it is refused.
    pub fn compile(source: &str) -> Result<Option<Self>, String> {
        let source = js_trim(source);
        if source.is_empty() {
            return Ok(None);
        }
        if source.len() > MAX_LENGTH {
            return Err("too long".to_string());
        }
        if source.matches('(').count() > MAX_GROUPS {
            return Err("too many groups".to_string());
        }
        let flags = Flags {
            icase: true,
            ..Flags::default()
        };
        // Without the `u` flag a JavaScript expression is made of UTF-16 code
        // units too, so `[😀]` is a class of two.
        let units: Vec<u16> = without_code_point_escapes(source).encode_utf16().collect();
        Regex::from_unicode(units.into_iter().map(u32::from), flags)
            .map(|regex| Some(Self(regex)))
            .map_err(|error| error.to_string())
    }

    pub fn matches(&self, process: &ProcessInfo) -> bool {
        self.matches_text(&process.name) || self.matches_text(&process.cmd)
    }

    /// Without the `u` flag a JavaScript expression reads UTF-16 code units,
    /// not characters.
    fn matches_text(&self, text: &str) -> bool {
        let units: Vec<u16> = text.encode_utf16().collect();
        self.0.find_from_ucs2(&units, 0).next().is_some()
    }
}

/// `\u{61}` is a code point for regress, and `u` sixty-one times for JavaScript
/// without the `u` flag.
fn without_code_point_escapes(source: &str) -> String {
    let mut text = String::with_capacity(source.len());
    let mut rest = source.chars().peekable();
    while let Some(c) = rest.next() {
        let escaped = if c == '\\' { rest.next() } else { None };
        match escaped {
            Some('u') if rest.peek() == Some(&'{') => text.push('u'),
            Some(escaped) => text.extend([c, escaped]),
            None => text.push(c),
        }
    }
    text
}

/// `String.prototype.localeCompare`, then the PID.
pub fn compare(a: &ProcessInfo, b: &ProcessInfo) -> Ordering {
    collator()
        .compare(&a.name, &b.name)
        .then(a.id.pid.cmp(&b.id.pid))
}

fn collator() -> &'static CollatorBorrowed<'static> {
    static COLLATOR: OnceLock<CollatorBorrowed<'static>> = OnceLock::new();
    COLLATOR.get_or_init(|| {
        CollatorBorrowed::try_new(Default::default(), CollatorOptions::default())
            .expect("the root collation is compiled in")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::process::ProcessId;
    use serde_json::Value;

    fn fixtures() -> Value {
        serde_json::from_str(include_str!("../../../test/fixtures/javascript.json")).unwrap()
    }

    fn processes(list: &Value) -> Vec<ProcessInfo> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|item| ProcessInfo {
                id: ProcessId {
                    pid: item["pid"].as_u64().unwrap() as u32,
                    started: 0,
                },
                name: item["name"].as_str().unwrap().to_string(),
                cmd: item["cmd"].as_str().unwrap_or("").to_string(),
            })
            .collect()
    }

    fn pids(list: &Value) -> Vec<u32> {
        list.as_array()
            .unwrap()
            .iter()
            .map(|pid| pid.as_u64().unwrap() as u32)
            .collect()
    }

    #[test]
    fn the_filter_field_answers_like_javascript() {
        let fixtures = fixtures();
        let processes = processes(&fixtures["processes"]);
        for case in fixtures["filters"].as_array().unwrap() {
            let needle = needle(case["value"].as_str().unwrap());
            assert_eq!(needle, case["shown"].as_str().unwrap());
            let found: Vec<u32> = processes
                .iter()
                .filter(|process| matches_needle(&needle, process))
                .map(|process| process.id.pid)
                .collect();
            assert_eq!(found, pids(&case["pids"]), "filter {:?}", case["value"]);
        }
    }

    #[test]
    fn expressions_answer_like_javascript() {
        let fixtures = fixtures();
        let processes = processes(&fixtures["processes"]);
        let mut differences = Vec::new();
        for case in fixtures["expressions"].as_array().unwrap() {
            let source = case["source"].as_str().unwrap();
            let found = match Prefilter::compile(source) {
                Err(reason) => Err(reason),
                Ok(prefilter) => Ok(processes
                    .iter()
                    .filter(|process| prefilter.as_ref().is_none_or(|p| p.matches(process)))
                    .map(|process| process.id.pid)
                    .collect::<Vec<_>>()),
            };
            let same = match (&found, case["pids"].is_null()) {
                (Err(_), refused) => refused,
                (Ok(_), true) => false,
                (Ok(found), false) => *found == pids(&case["pids"]),
            };
            if !same {
                differences.push(format!("{source}: {found:?}, JavaScript {}", case["pids"]));
            }
        }
        assert!(differences.is_empty(), "{differences:#?}");
    }

    #[test]
    fn negative_lookaheads_are_still_accepted() {
        let prefilter = Prefilter::compile("^(?!.*Helper).*node").unwrap().unwrap();
        assert!(prefilter.matches_text("node server.js"));
        assert!(!prefilter.matches_text("node Helper"));
    }

    #[test]
    fn names_sort_like_locale_compare() {
        let fixtures = fixtures();
        let expected = processes(&fixtures["sorted"]);
        let mut sorted = expected.clone();
        sorted.reverse();
        sorted.sort_by(compare);
        let names = |list: &[ProcessInfo]| -> Vec<String> {
            list.iter()
                .map(|p| format!("{} {}", p.name, p.id.pid))
                .collect()
        };
        assert_eq!(names(&sorted), names(&expected));
    }

    #[test]
    fn an_absurd_expression_is_refused_rather_than_crashing() {
        let nested = |depth| format!("{}a{}", "(".repeat(depth), ")".repeat(depth));
        assert!(Prefilter::compile(&nested(1500)).is_err());
        assert!(Prefilter::compile(&"a|".repeat(50_000)).is_err());

        let process = ProcessInfo {
            id: ProcessId { pid: 1, started: 1 },
            name: "a".repeat(2000),
            cmd: String::new(),
        };
        for fine in [
            nested(MAX_GROUPS),
            "a|".repeat(MAX_LENGTH / 2),
            "a?".repeat(MAX_LENGTH / 2),
            "^".repeat(MAX_LENGTH),
        ] {
            assert!(Prefilter::compile(&fine)
                .unwrap()
                .unwrap()
                .matches(&process));
        }
        assert!(Prefilter::compile(&"[".repeat(MAX_LENGTH)).is_err());
    }
}
