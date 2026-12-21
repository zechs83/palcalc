//! C#'s `ValueCollectingVisitor` and `ValueEmittingVisitor`: they take the values whose path
//! is a base path followed by one of a few keys (`.worldSaveData.CharacterSaveParameterMap`
//! + `.Key.PlayerUId`). The collecting one keeps the last value per key; the emitting one
//!   passes each value on as it comes.
//!
//! "Ignoring case" here ignores the case of ASCII letters only. C#'s `OrdinalIgnoreCase` also
//! matches other letters by case, but property names in saves are plain ASCII.

use palcalc_gvas::Event;

use crate::value::Value;

/// Which key, if any, `path` is: it starts with `base` and the rest is one of `keys`.
pub(crate) fn key_at(path: &str, base: &str, keys: &[&str], case_sensitive: bool) -> Option<usize> {
    let starts = path.len() >= base.len()
        && path.is_char_boundary(base.len())
        && same(&path[..base.len()], base, case_sensitive);
    if !starts {
        return None;
    }
    let rest = &path[base.len()..];
    keys.iter().position(|k| same(rest, k, case_sensitive))
}

fn same(a: &str, b: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        a == b
    } else {
        a.eq_ignore_ascii_case(b)
    }
}

/// Collects the last value seen for each key (C# `ValueCollectingVisitor`).
pub(crate) struct Collector {
    base: String,
    keys: &'static [&'static str],
    case_sensitive: bool,
    values: Vec<Option<Value>>,
}

impl Collector {
    pub(crate) fn new(
        base: impl Into<String>,
        keys: &'static [&'static str],
        case_sensitive: bool,
    ) -> Self {
        Collector {
            base: base.into(),
            keys,
            case_sensitive,
            values: vec![None; keys.len()],
        }
    }

    /// Takes the event's value if its path is one of the keys. C# logs a warning when a key
    /// comes twice (and keeps the later value); that goes to `warnings`.
    pub(crate) fn visit(&mut self, path: &str, event: &Event<'_>, warnings: &mut Vec<String>) {
        let Some(key) = key_at(path, &self.base, self.keys, self.case_sensitive) else {
            return;
        };
        let Some(value) = Value::collected(event) else {
            return;
        };
        if self.values[key].is_some() {
            warnings.push(format!(
                "value was already collected for {path}, overwriting with new {value:?}"
            ));
        }
        self.values[key] = Some(value);
    }

    /// The value for key number `key` (its position in the list given to [`Collector::new`]).
    pub(crate) fn get(&self, key: usize) -> Option<&Value> {
        self.values[key].as_ref()
    }

    /// C#'s `dictionary[key]`: fails when the key wasn't seen.
    pub(crate) fn require(&self, key: usize) -> Result<&Value, String> {
        self.get(key).ok_or_else(|| {
            format!(
                "The given key '{}' was not present in the dictionary.",
                self.keys[key]
            )
        })
    }
}

/// Passes on every value at one key (C# `ValueEmittingVisitor` with one key, the only way
/// the save reader uses it).
pub(crate) struct Emitter {
    base: String,
    key: [&'static str; 1],
}

impl Emitter {
    pub(crate) fn new(base: impl Into<String>, key: &'static str) -> Self {
        Emitter {
            base: base.into(),
            key: [key],
        }
    }

    /// The event's value, if its path is the key (always ignoring case: every C# caller
    /// does).
    pub(crate) fn visit(&self, path: &str, event: &Event<'_>) -> Option<Value> {
        key_at(path, &self.base, &self.key, false)?;
        Value::emitted(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_follow_the_base() {
        let keys = [".Key.PlayerUId", ".Key.InstanceId"];
        let base = ".a.Map";
        assert_eq!(key_at(".a.Map.Key.PlayerUId", base, &keys, false), Some(0));
        assert_eq!(key_at(".A.MAP.key.instanceid", base, &keys, false), Some(1));
        assert_eq!(key_at(".A.MAP.key.instanceid", base, &keys, true), None);
        assert_eq!(key_at(".a.Map.Key.PlayerUId.X", base, &keys, false), None);
        assert_eq!(key_at(".a.Ma", base, &keys, false), None);
        // A longer name that starts like the base still counts, as in C#: the rest just
        // doesn't match a key.
        assert_eq!(key_at(".a.MapX.Key.PlayerUId", base, &keys, false), None);
    }
}
