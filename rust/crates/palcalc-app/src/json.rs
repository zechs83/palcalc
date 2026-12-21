//! JSON read and written the way the C# app's `System.Text.Json` settings do, so the
//! files in `data/` stay interchangeable with PalCalc Avalonia Edition:
//!
//! - **Reading:** strict JSON, plus `//` and `/* */` comments and a trailing comma after
//!   the last item (`ReadCommentHandling.Skip`, `AllowTrailingCommas`). A UTF-8 byte-order
//!   mark is skipped. Anything else fails, like C#'s `JsonException`.
//! - **Writing:** two-space indentation, `\n` line ends, and the default escaping: control
//!   characters, `" & ' + < > \` and the backtick, and everything outside ASCII as
//!   `\uXXXX` (with surrogate pairs), except `\b \t \n \f \r \\` written short.
//!
//! Object members keep their order and repeats; lookups take the last one, as C# does.

use std::fmt::Write as _;

/// A parsed JSON value. Numbers keep their text: each field decides what it accepts.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

/// The document isn't valid JSON (C# `JsonException`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError(pub String);

impl std::fmt::Display for JsonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

/// System.Text.Json's default maximum depth.
const MAX_DEPTH: usize = 64;

impl Value {
    /// The last member called `name` (C# reads every repeat; the last one wins).
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members
                .iter()
                .rev()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Parses a whole file. Empty input is an error, like C#'s.
pub fn parse(bytes: &[u8]) -> Result<Value, JsonError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| JsonError("not UTF-8".into()))?;
    let mut p = Parser {
        s: text.as_bytes(),
        text,
        at: 0,
    };
    p.skip_blank()?;
    if p.at >= p.s.len() {
        return Err(JsonError("the file holds no JSON".into()));
    }
    let value = p.value(0)?;
    p.skip_blank()?;
    if p.at < p.s.len() {
        return Err(p.error("more after the end of the document"));
    }
    Ok(value)
}

struct Parser<'a> {
    s: &'a [u8],
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn error(&self, what: &str) -> JsonError {
        JsonError(format!("{what} at byte {}", self.at))
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    /// Whitespace and comments.
    fn skip_blank(&mut self) -> Result<(), JsonError> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.at += 1,
                Some(b'/') => match self.s.get(self.at + 1) {
                    Some(b'/') => {
                        self.at += 2;
                        while let Some(c) = self.peek() {
                            if c == b'\n' || c == b'\r' {
                                break;
                            }
                            self.at += 1;
                        }
                    }
                    Some(b'*') => {
                        let start = self.at;
                        self.at += 2;
                        loop {
                            match self.peek() {
                                None => {
                                    self.at = start;
                                    return Err(self.error("unfinished comment"));
                                }
                                Some(b'*') if self.s.get(self.at + 1) == Some(&b'/') => {
                                    self.at += 2;
                                    break;
                                }
                                _ => self.at += 1,
                            }
                        }
                    }
                    _ => return Err(self.error("unexpected '/'")),
                },
                _ => return Ok(()),
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, JsonError> {
        match self.peek() {
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.array(depth + 1),
            Some(b'"') => Ok(Value::String(self.string()?)),
            Some(b't') => self.word("true", Value::Bool(true)),
            Some(b'f') => self.word("false", Value::Bool(false)),
            Some(b'n') => self.word("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.error("expected a value")),
        }
    }

    fn word(&mut self, word: &str, value: Value) -> Result<Value, JsonError> {
        if self.s[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(self.error("unknown word"))
        }
    }

    fn number(&mut self) -> Result<Value, JsonError> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at += 1;
                }
            }
            _ => return Err(self.error("bad number")),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error("bad number"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.error("bad number"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
        }
        // A number must end at a delimiter ("01" or "1x" are errors).
        match self.peek() {
            None | Some(b' ' | b'\t' | b'\n' | b'\r' | b',' | b']' | b'}' | b'/') => {
                Ok(Value::Number(self.text[start..self.at].to_owned()))
            }
            _ => Err(self.error("bad number")),
        }
    }

    fn string(&mut self) -> Result<String, JsonError> {
        self.at += 1; // the opening quote
        let mut out = String::new();
        // UTF-16 units from \u escapes, joined into characters at the end of a run.
        let mut units: Vec<u16> = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.error("unfinished string"));
            };
            if c != b'\\' && !units.is_empty() {
                out.push_str(&utf16(&units).ok_or_else(|| self.error("bad \\u escape"))?);
                units.clear();
            }
            match c {
                b'"' => {
                    self.at += 1;
                    return Ok(out);
                }
                0..=0x1F => return Err(self.error("control character in a string")),
                b'\\' => {
                    let esc = self.s.get(self.at + 1).copied();
                    let short = match esc {
                        Some(b'"') => Some('"'),
                        Some(b'\\') => Some('\\'),
                        Some(b'/') => Some('/'),
                        Some(b'b') => Some('\u{8}'),
                        Some(b'f') => Some('\u{c}'),
                        Some(b'n') => Some('\n'),
                        Some(b'r') => Some('\r'),
                        Some(b't') => Some('\t'),
                        Some(b'u') => None,
                        _ => return Err(self.error("bad escape")),
                    };
                    if let Some(ch) = short {
                        if !units.is_empty() {
                            out.push_str(
                                &utf16(&units).ok_or_else(|| self.error("bad \\u escape"))?,
                            );
                            units.clear();
                        }
                        out.push(ch);
                        self.at += 2;
                    } else {
                        let hex = self
                            .text
                            .get(self.at + 2..self.at + 6)
                            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                            .ok_or_else(|| self.error("bad \\u escape"))?;
                        units.push(u16::from_str_radix(hex, 16).unwrap());
                        self.at += 6;
                    }
                }
                _ => {
                    // Copy one UTF-8 character.
                    let ch = self.text[self.at..].chars().next().unwrap();
                    out.push(ch);
                    self.at += ch.len_utf8();
                }
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        self.at += 1;
        let mut items = Vec::new();
        self.skip_blank()?;
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_blank()?;
            items.push(self.value(depth)?);
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.skip_blank()?;
                    if self.peek() == Some(b']') {
                        self.at += 1;
                        return Ok(Value::Array(items));
                    }
                }
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.error("expected ',' or ']'")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, JsonError> {
        if depth > MAX_DEPTH {
            return Err(self.error("nested too deeply"));
        }
        self.at += 1;
        let mut members = Vec::new();
        self.skip_blank()?;
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_blank()?;
            if self.peek() != Some(b'"') {
                return Err(self.error("expected a name"));
            }
            let name = self.string()?;
            self.skip_blank()?;
            if self.peek() != Some(b':') {
                return Err(self.error("expected ':'"));
            }
            self.at += 1;
            self.skip_blank()?;
            let value = self.value(depth)?;
            members.push((name, value));
            self.skip_blank()?;
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.skip_blank()?;
                    if self.peek() == Some(b'}') {
                        self.at += 1;
                        return Ok(Value::Object(members));
                    }
                }
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err(self.error("expected ',' or '}'")),
            }
        }
    }
}

/// UTF-16 units to text; a lone surrogate is an error (C# can't turn it into a string).
fn utf16(units: &[u16]) -> Option<String> {
    char::decode_utf16(units.iter().copied())
        .collect::<Result<String, _>>()
        .ok()
}

/// Writes JSON the way the C# app's settings writer does.
#[derive(Default)]
pub struct Writer {
    out: String,
    /// One entry per open object or array: whether it has an item yet.
    open: Vec<bool>,
    /// A property name was just written, so the next value goes on its line.
    after_property: bool,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn finish(self) -> String {
        self.out
    }

    fn new_line(&mut self) {
        self.out.push('\n');
        for _ in 0..self.open.len() {
            self.out.push_str("  ");
        }
    }

    /// Before an array item or a property: the comma and the line break.
    fn next_item(&mut self) {
        if let Some(has) = self.open.last_mut() {
            let had = *has;
            *has = true;
            if had {
                self.out.push(',');
            }
            self.new_line();
        }
    }

    fn start_value(&mut self) {
        if self.after_property {
            self.after_property = false;
        } else {
            self.next_item();
        }
    }

    pub fn property(&mut self, name: &str) {
        self.next_item();
        escape(&mut self.out, name);
        self.out.push_str(": ");
        self.after_property = true;
    }

    pub fn begin_object(&mut self) {
        self.start_value();
        self.out.push('{');
        self.open.push(false);
    }

    pub fn end_object(&mut self) {
        self.end('}');
    }

    pub fn begin_array(&mut self) {
        self.start_value();
        self.out.push('[');
        self.open.push(false);
    }

    pub fn end_array(&mut self) {
        self.end(']');
    }

    fn end(&mut self, close: char) {
        if self.open.pop() == Some(true) {
            self.new_line();
        }
        self.out.push(close);
    }

    pub fn string(&mut self, value: &str) {
        self.start_value();
        escape(&mut self.out, value);
    }

    pub fn bool(&mut self, value: bool) {
        self.start_value();
        self.out.push_str(if value { "true" } else { "false" });
    }

    pub fn int(&mut self, value: i64) {
        self.start_value();
        let _ = write!(self.out, "{value}");
    }

    pub fn null(&mut self) {
        self.start_value();
        self.out.push_str("null");
    }

    /// A string property, left out when there is no value (C# `WhenWritingNull`).
    pub fn opt_string(&mut self, name: &str, value: Option<&str>) {
        if let Some(v) = value {
            self.property(name);
            self.string(v);
        }
    }

    pub fn opt_bool(&mut self, name: &str, value: Option<bool>) {
        if let Some(v) = value {
            self.property(name);
            self.bool(v);
        }
    }

    pub fn int_property(&mut self, name: &str, value: i64) {
        self.property(name);
        self.int(value);
    }

    /// A list of strings (an item may be null), left out when there is no list.
    pub fn opt_strings(&mut self, name: &str, value: Option<&[Option<String>]>) {
        if let Some(list) = value {
            self.property(name);
            self.begin_array();
            for item in list {
                match item {
                    Some(s) => self.string(s),
                    None => self.null(),
                }
            }
            self.end_array();
        }
    }
}

/// A JSON string as C#'s default encoder writes it.
pub fn escape(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\\' => out.push_str("\\\\"),
            '"' | '&' | '\'' | '+' | '<' | '>' | '`' | '\u{7f}' | '\0'..='\u{1f}' => {
                let _ = write!(out, "\\u{:04X}", ch as u32);
            }
            ' '..='~' => out.push(ch),
            _ => {
                let mut units = [0u16; 2];
                for unit in ch.encode_utf16(&mut units) {
                    let _ = write!(out, "\\u{unit:04X}");
                }
            }
        }
    }
    out.push('"');
}
