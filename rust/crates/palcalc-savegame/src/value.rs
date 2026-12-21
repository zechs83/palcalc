//! The values C#'s collecting visitors keep (each boxed into an `object`), and what C# does
//! with them afterwards: `Convert.ToInt32`, casts like `(string)` and `(Guid)`, and
//! `ToString()`. Where C# would throw, these return an error, so a save C# can't read isn't
//! read here either.

use palcalc_gvas::{Color, Event, Guid, LinearColor, Quat, Vector};

/// One value, as C# boxes it. A `FixedPoint64Property` is reported to C# visitors as an
/// `int`, so it becomes [`Value::Int`]; a `DateTime` is a `ulong` but stays apart because only
/// the collecting visitor takes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Byte(u8),
    Int(i32),
    UInt16(u16),
    UInt32(u32),
    Int64(i64),
    UInt64(u64),
    Float(f32),
    Str(String),
    Bool(bool),
    Guid(Guid),
    DateTime(u64),
    Vector(Vector),
    Quat(Quat),
    LinearColor(LinearColor),
    Color(Color),
}

impl Value {
    /// The value C#'s `ValueCollectingVisitor` keeps for an event, if it keeps one.
    pub(crate) fn collected(event: &Event<'_>) -> Option<Value> {
        Some(match *event {
            Event::DateTime(v) => Value::DateTime(v),
            Event::Vector(v) => Value::Vector(v),
            Event::Quat(v) => Value::Quat(v),
            Event::LinearColor(v) => Value::LinearColor(v),
            Event::Color(v) => Value::Color(v),
            _ => return Value::emitted(event),
        })
    }

    /// The value C#'s `ValueEmittingVisitor` passes on for an event, if any. Unlike the
    /// collecting one, it has no `VisitDateTime`, `VisitVector`, ... of its own.
    pub(crate) fn emitted(event: &Event<'_>) -> Option<Value> {
        Some(match *event {
            Event::Byte(v) => Value::Byte(v),
            Event::Int(v) | Event::FixedPoint64(v) => Value::Int(v),
            Event::UInt16(v) => Value::UInt16(v),
            Event::UInt32(v) => Value::UInt32(v),
            Event::Int64(v) => Value::Int64(v),
            Event::UInt64(v) => Value::UInt64(v),
            Event::Float(v) => Value::Float(v),
            Event::Str(v) => Value::Str(v.to_owned()),
            Event::Bool(v) => Value::Bool(v),
            Event::Guid(v) => Value::Guid(v),
            _ => return None,
        })
    }

    /// The .NET type's name, for error messages.
    fn type_name(&self) -> &'static str {
        match self {
            Value::Byte(_) => "Byte",
            Value::Int(_) => "Int32",
            Value::UInt16(_) => "UInt16",
            Value::UInt32(_) => "UInt32",
            Value::Int64(_) => "Int64",
            Value::UInt64(_) | Value::DateTime(_) => "UInt64",
            Value::Float(_) => "Single",
            Value::Str(_) => "String",
            Value::Bool(_) => "Boolean",
            Value::Guid(_) => "Guid",
            Value::Vector(_) => "VectorLiteral",
            Value::Quat(_) => "QuaternionLiteral",
            Value::LinearColor(_) => "LinearColorLiteral",
            Value::Color(_) => "ColorLiteral",
        }
    }

    fn cast_error(&self, to: &str) -> String {
        format!("Unable to cast a {} value to {to}", self.type_name())
    }

    /// C# `Convert.ToInt32(object)`: whole numbers if they fit, floats rounded half to even,
    /// `true` as 1, text parsed; anything else fails.
    pub(crate) fn to_i32(&self) -> Result<i32, String> {
        let overflow = || "Value was either too large or too small for an Int32.".to_owned();
        match *self {
            Value::Byte(v) => Ok(v.into()),
            Value::Int(v) => Ok(v),
            Value::UInt16(v) => Ok(v.into()),
            Value::UInt32(v) => i32::try_from(v).map_err(|_| overflow()),
            Value::Int64(v) => i32::try_from(v).map_err(|_| overflow()),
            Value::UInt64(v) | Value::DateTime(v) => i32::try_from(v).map_err(|_| overflow()),
            Value::Float(v) => {
                let v = f64::from(v);
                // (NaN fails both checks)
                if (-2147483648.5..2147483647.5).contains(&v) {
                    Ok(v.round_ties_even() as i32)
                } else {
                    Err(overflow())
                }
            }
            Value::Bool(v) => Ok(v.into()),
            Value::Str(ref s) => parse_i32(s),
            _ => Err(self.cast_error("Int32")),
        }
    }

    /// C# `(bool)value`: only a boolean.
    pub(crate) fn as_bool(&self) -> Result<bool, String> {
        match *self {
            Value::Bool(v) => Ok(v),
            _ => Err(self.cast_error("Boolean")),
        }
    }

    /// C# `(int)value`: only an `int` (no conversion from other numbers).
    pub(crate) fn as_int(&self) -> Result<i32, String> {
        match *self {
            Value::Int(v) => Ok(v),
            _ => Err(self.cast_error("Int32")),
        }
    }

    /// C# `(Guid)value` or `(Guid?)value`: only an ID.
    pub(crate) fn as_guid(&self) -> Result<Guid, String> {
        match *self {
            Value::Guid(v) => Ok(v),
            _ => Err(self.cast_error("Guid")),
        }
    }

    /// C# `(string)value`: only text.
    pub(crate) fn as_str(&self) -> Result<&str, String> {
        match self {
            Value::Str(v) => Ok(v),
            _ => Err(self.cast_error("String")),
        }
    }

    /// C# `value.ToString()`. Whole numbers, booleans, text, and IDs only: for floats and
    /// the structures C#'s answer depends on the computer's language settings or on class
    /// names, and no save has text there, so those fail here (C# would carry on).
    pub(crate) fn to_text(&self) -> Result<String, String> {
        Ok(match self {
            Value::Byte(v) => v.to_string(),
            Value::Int(v) => v.to_string(),
            Value::UInt16(v) => v.to_string(),
            Value::UInt32(v) => v.to_string(),
            Value::Int64(v) => v.to_string(),
            Value::UInt64(v) | Value::DateTime(v) => v.to_string(),
            Value::Bool(true) => "True".to_owned(),
            Value::Bool(false) => "False".to_owned(),
            Value::Str(v) => v.clone(),
            Value::Guid(v) => v.to_string(),
            _ => {
                return Err(format!(
                    "a {} value where text was expected isn't supported",
                    self.type_name()
                ));
            }
        })
    }
}

/// C# `int.Parse(text)` (what `Convert.ToInt32` does with text): spaces around it, a sign,
/// then digits; trailing `\0`s are ignored too.
fn parse_i32(text: &str) -> Result<i32, String> {
    let format = || format!("The input string '{text}' was not in a correct format.");
    let is_space = |c: char| matches!(c, '\u{9}'..='\u{d}' | ' ');
    let s = text.trim_start_matches(is_space);
    let s = s.trim_end_matches('\0').trim_end_matches(is_space);
    let (negative, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format());
    }
    let mut value: i64 = 0;
    for b in digits.bytes() {
        value = value * 10 + i64::from(b - b'0');
        if value > 1 << 31 {
            return Err("Value was either too large or too small for an Int32.".to_owned());
        }
    }
    let value = if negative { -value } else { value };
    i32::try_from(value).map_err(|_| "Value was either too large or too small for an Int32.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_convert_like_convert_to_int32() {
        assert_eq!(Value::Byte(200).to_i32(), Ok(200));
        assert_eq!(Value::Bool(true).to_i32(), Ok(1));
        assert_eq!(Value::Float(2.5).to_i32(), Ok(2));
        assert_eq!(Value::Float(3.5).to_i32(), Ok(4));
        assert_eq!(Value::Float(-2.5).to_i32(), Ok(-2));
        assert!(Value::Float(f32::NAN).to_i32().is_err());
        assert!(Value::Float(3e9).to_i32().is_err());
        assert!(Value::UInt32(u32::MAX).to_i32().is_err());
        assert!(Value::Int64(-(1 << 31) - 1).to_i32().is_err());
        assert_eq!(Value::Int64(-(1 << 31)).to_i32(), Ok(i32::MIN));
        assert!(Value::Guid(Guid::default()).to_i32().is_err());
    }

    #[test]
    fn text_parses_like_int_parse() {
        let p = |s: &str| Value::Str(s.into()).to_i32();
        assert_eq!(p(" 42 "), Ok(42));
        assert_eq!(p("-7"), Ok(-7));
        assert_eq!(p("+7\0\0"), Ok(7));
        assert_eq!(p("-2147483648"), Ok(i32::MIN));
        assert!(p("2147483648").is_err());
        assert!(p("").is_err());
        assert!(p("- 1").is_err());
        assert!(p("1 2").is_err());
        assert!(p("0x10").is_err());
    }

    #[test]
    fn casts_take_only_their_own_type() {
        assert!(Value::Byte(1).as_int().is_err());
        assert_eq!(Value::Int(1).as_int(), Ok(1));
        assert!(Value::Int(1).as_bool().is_err());
        assert!(Value::Int(1).as_str().is_err());
        assert_eq!(Value::Bool(false).to_text(), Ok("False".into()));
        assert!(Value::Float(1.0).to_text().is_err());
    }
}
