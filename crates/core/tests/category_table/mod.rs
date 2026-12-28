//! Reads Sowel's `src/shared/category-table.ts` (its spec 268): what each category means, as the
//! snapshot keeps it (spec 120). Only the literals the table is written with are understood:
//! objects, spreads of a constant, arrays, strings and words.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// What Sowel's table says of a category, its sentence left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meaning {
    /// The accepted types, the usual one first. Empty: any type.
    pub types: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub accepts: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_true: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<String>,
}

#[derive(Debug, Clone)]
enum Literal {
    Object(BTreeMap<String, Literal>),
    Array(Vec<Literal>),
    Text(String),
    /// An identifier this reader has no use for.
    Word,
}

struct Parser<'a> {
    chars: &'a [char],
    at: usize,
    constants: &'a BTreeMap<String, Literal>,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<char> {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.chars.get(self.at).copied()
    }

    /// Takes `c` when it comes next.
    fn take(&mut self, c: char) -> bool {
        let next = self.peek() == Some(c);
        if next {
            self.at += 1;
        }
        next
    }

    fn word(&mut self) -> String {
        self.peek();
        let start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        {
            self.at += 1;
        }
        self.chars[start..self.at].iter().collect()
    }

    fn text(&mut self, quote: char) -> Result<String, String> {
        let mut out = String::new();
        while let Some(&c) = self.chars.get(self.at) {
            self.at += 1;
            if c == quote {
                return Ok(out);
            }
            if c == '\\' {
                if let Some(&escaped) = self.chars.get(self.at) {
                    out.push(escaped);
                    self.at += 1;
                }
                continue;
            }
            out.push(c);
        }
        Err("a string is not closed".into())
    }

    fn value(&mut self) -> Result<Literal, String> {
        match self.peek() {
            Some('{') => {
                self.at += 1;
                let mut fields = BTreeMap::new();
                while !self.take('}') {
                    if self.take('.') {
                        self.take('.');
                        self.take('.');
                        // A spread: the word may start with the dots already taken.
                        let name = self.word();
                        match self.constants.get(&name) {
                            Some(Literal::Object(spread)) => fields.extend(spread.clone()),
                            _ => return Err(format!("unknown spread ...{name}")),
                        }
                    } else {
                        let key = match self.peek() {
                            Some(q @ ('"' | '\'')) => {
                                self.at += 1;
                                self.text(q)?
                            }
                            _ => self.word(),
                        };
                        if key.is_empty() || !self.take(':') {
                            return Err(format!("no `key:` near position {}", self.at));
                        }
                        let value = self.value()?;
                        fields.insert(key, value);
                    }
                    self.take(',');
                }
                Ok(Literal::Object(fields))
            }
            Some('[') => {
                self.at += 1;
                let mut items = Vec::new();
                while !self.take(']') {
                    items.push(self.value()?);
                    self.take(',');
                }
                Ok(Literal::Array(items))
            }
            Some(q @ ('"' | '\'' | '`')) => {
                self.at += 1;
                Ok(Literal::Text(self.text(q)?))
            }
            _ => {
                let word = self.word();
                if word.is_empty() {
                    return Err(format!("no value near position {}", self.at));
                }
                Ok(self.constants.get(&word).cloned().unwrap_or(Literal::Word))
            }
        }
    }
}

/// The value given to `const <name>` in a text without comments.
fn constant(
    text: &str,
    name: &str,
    constants: &BTreeMap<String, Literal>,
) -> Result<Literal, String> {
    let at = [format!("const {name}:"), format!("const {name} ")]
        .iter()
        .find_map(|head| text.find(head.as_str()))
        .ok_or_else(|| format!("const {name} not found"))?;
    let equals = text[at..]
        .find('=')
        .ok_or_else(|| format!("const {name} has no value"))?;
    let chars: Vec<char> = text[at + equals + 1..].chars().collect();
    Parser {
        chars: &chars,
        at: 0,
        constants,
    }
    .value()
    .map_err(|e| format!("const {name}: {e}"))
}

fn text_of(value: Option<&Literal>) -> Option<String> {
    match value {
        Some(Literal::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn texts_of(value: Option<&Literal>) -> Option<Vec<String>> {
    match value {
        Some(Literal::Array(items)) => items.iter().map(|i| text_of(Some(i))).collect(),
        _ => None,
    }
}

/// The rules of `DATA_CATEGORIES` or `ORDER_CATEGORIES` (the text stripped of its comments).
pub fn meanings(text: &str, table: &str) -> Result<BTreeMap<String, Meaning>, String> {
    let mut constants = BTreeMap::new();
    for name in ["CELSIUS", "PERCENT", "ANY"] {
        if text.contains(&format!("const {name}")) {
            let value = constant(text, name, &constants)?;
            constants.insert(name.to_string(), value);
        }
    }
    let Literal::Object(rules) = constant(text, table, &constants)? else {
        return Err(format!("{table} is not an object"));
    };
    let mut out = BTreeMap::new();
    for (category, rule) in rules {
        let Literal::Object(rule) = rule else {
            return Err(format!("{table}.{category} is not an object"));
        };
        let types = texts_of(rule.get("types"))
            .ok_or_else(|| format!("{table}.{category}: no list of types"))?;
        out.insert(
            category,
            Meaning {
                types,
                unit: text_of(rule.get("unit")),
                accepts: texts_of(rule.get("accepts"))
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
                when_true: text_of(rule.get("whenTrue")),
                counts: text_of(rule.get("counts")),
            },
        );
    }
    if out.is_empty() {
        return Err(format!("{table} has no rule"));
    }
    Ok(out)
}
