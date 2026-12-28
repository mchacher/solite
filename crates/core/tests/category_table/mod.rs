//! Reads Sowel's `src/shared/category-table.ts` (its spec 268), what each category means, and its
//! `src/shared/equipment-contracts.ts` (its spec 271), the roles of each equipment type, as the
//! snapshot keeps them (specs 120 and 127). Only the literals the two are written with are
//! understood: objects, arrays, spreads of a constant, calls, strings, words, and the two ways Sowel
//! derives a list of roles from another (`Parser::derived`).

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
    /// `name(...)`: the function and its arguments.
    Call(String, Vec<Literal>),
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

    /// The constant spread next (`...NAME`), `None` when what comes next is no spread.
    fn spread(&mut self) -> Result<Option<Literal>, String> {
        if !self.take('.') {
            return Ok(None);
        }
        self.take('.');
        self.take('.');
        let name = self.word();
        if let Some(derived) = self.derived(&name)? {
            return Ok(Some(derived));
        }
        self.constants
            .get(&name)
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("unknown spread ...{name}"))
    }

    /// The list `name` makes from a constant one: `LIST.map(...)` that only marks each role
    /// `ownUse`, or `LIST.filter(...)` that leaves one role out. Anything else done to a constant
    /// is refused, not guessed; `None` when `name` is no method of a constant.
    fn derived(&mut self, name: &str) -> Result<Option<Literal>, String> {
        let Some((list, method)) = name.split_once('.') else {
            return Ok(None);
        };
        let Some(Literal::Array(roles)) = self.constants.get(list) else {
            return Ok(None);
        };
        let mut depth = 0;
        let mut written = String::new();
        while let Some(c) = self.peek() {
            self.at += 1;
            depth += i32::from(c == '(') - i32::from(c == ')');
            written.push(c);
            if depth == 0 {
                break;
            }
        }
        if method == "map" && written == "((r):ContractRole=>({...r,ownUse:true}))" {
            return Ok(Some(Literal::Array(roles.clone())));
        }
        let left_out = written
            .strip_prefix("((r)=>r.role!==\"")
            .and_then(|rest| rest.strip_suffix("\")"));
        match left_out {
            Some(role) if method == "filter" => {
                let kept = roles.iter().filter(|r| match r {
                    Literal::Call(_, args) => text_of(args.first()).as_deref() != Some(role),
                    _ => true,
                });
                Ok(Some(Literal::Array(kept.cloned().collect())))
            }
            _ => Err(format!("{list}.{method}{written} is not understood")),
        }
    }

    fn items(&mut self, end: char) -> Result<Vec<Literal>, String> {
        let mut items = Vec::new();
        while !self.take(end) {
            match self.spread()? {
                Some(Literal::Array(spread)) => items.extend(spread),
                Some(_) => return Err("a spread that is no array".into()),
                None => items.push(self.value()?),
            }
            self.take(',');
        }
        Ok(items)
    }

    fn value(&mut self) -> Result<Literal, String> {
        match self.peek() {
            Some('{') => {
                self.at += 1;
                let mut fields = BTreeMap::new();
                while !self.take('}') {
                    if let Some(spread) = self.spread()? {
                        let Literal::Object(spread) = spread else {
                            return Err("a spread that is no object".into());
                        };
                        fields.extend(spread);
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
                Ok(Literal::Array(self.items(']')?))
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
                if let Some(derived) = self.derived(&word)? {
                    return Ok(derived);
                }
                if self.take('(') {
                    return Ok(Literal::Call(word, self.items(')')?));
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

/// What a role reads and accepts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Points {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub data: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub orders: BTreeSet<String>,
}

/// Equipment type, then role (the alias): two entries of one role are one.
pub type Contracts = BTreeMap<String, BTreeMap<String, Points>>;

/// `EQUIPMENT_CONTRACTS` (the text stripped of its comments): each role is a call, `reading(name,
/// category...)` or `role` and `always(name, [data], [orders], ...)`.
pub fn contracts(text: &str) -> Result<Contracts, String> {
    let mut constants = BTreeMap::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("const ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_uppercase() || *c == '_')
            .collect();
        if rest[name.len()..].starts_with([' ', ':']) && !name.is_empty() {
            let value = constant(text, &name, &constants)?;
            constants.insert(name, value);
        }
    }
    let Literal::Object(types) = constant(text, "EQUIPMENT_CONTRACTS", &constants)? else {
        return Err("EQUIPMENT_CONTRACTS is not an object".into());
    };
    let mut out = Contracts::new();
    for (kind, contract) in types {
        let roles = match &contract {
            Literal::Object(fields) => fields.get("roles"),
            _ => None,
        };
        let Some(Literal::Array(roles)) = roles else {
            return Err(format!("{kind}: no list of roles"));
        };
        let of_type: &mut BTreeMap<String, Points> = out.entry(kind.clone()).or_default();
        for role in roles {
            let Literal::Call(function, args) = role else {
                return Err(format!("{kind}: a role that is no call"));
            };
            let Some(name) = text_of(args.first()) else {
                return Err(format!("{kind}: a role without a name"));
            };
            let (data, orders) = match function.as_str() {
                "reading" => (
                    args[1..].iter().filter_map(|a| text_of(Some(a))).collect(),
                    vec![],
                ),
                "role" | "always" => (
                    texts_of(args.get(1)).unwrap_or_default(),
                    texts_of(args.get(2)).unwrap_or_default(),
                ),
                other => return Err(format!("{kind}: unknown function {other}")),
            };
            if data.is_empty() && orders.is_empty() {
                return Err(format!("{kind}.{name}: no category"));
            }
            let points = of_type.entry(name).or_default();
            points.data.extend(data);
            points.orders.extend(orders);
        }
    }
    Ok(out)
}
