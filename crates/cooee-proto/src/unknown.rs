use std::cell::RefCell;

use serde::de::{
    DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, IntoDeserializer, VariantAccess,
    Visitor,
    value::{MapDeserializer, SeqDeserializer},
};
use serde::{Deserialize, forward_to_deserialize_any};
use serde_json::{Error, Value};

/// The keys in `value` that `T` and the structs in it don't have (`fuse`, `mail.fuse`, `mcp[0].fuse`, `mcp[0][3]`), or why it couldn't look at all of it; it doesn't look inside a tagged enum.
pub fn unknown_keys<T: DeserializeOwned>(value: Value) -> Result<Vec<String>, Error> {
    let found = RefCell::default();
    let at = String::new();
    T::deserialize(Watch {
        value,
        at,
        found: &found,
    })?;
    Ok(found.into_inner())
}

struct Watch<'a> {
    value: Value,
    at: String,
    found: &'a RefCell<Vec<String>>,
}

impl Watch<'_> {
    fn key(&self, k: &str) -> String {
        if self.at.is_empty() {
            k.to_owned()
        } else {
            format!("{}.{k}", self.at)
        }
    }

    fn extra(&self, fields: &[&str]) {
        if let Value::Object(o) = &self.value {
            let extra = o.keys().filter(|k| !fields.contains(&k.as_str()));
            self.found.borrow_mut().extend(extra.map(|k| self.key(k)));
        }
    }
}

impl IntoDeserializer<'_, Error> for Watch<'_> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Watch<'_> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(mut self, visitor: V) -> Result<V::Value, Error> {
        let found = self.found;
        match self.value.take() {
            Value::Object(o) => {
                visitor.visit_map(MapDeserializer::new(o.into_iter().map(|(k, value)| {
                    let at = self.key(&k);
                    (k, Watch { value, at, found })
                })))
            }
            Value::Array(a) => {
                let mut rows = a.into_iter().enumerate().map(|(i, value)| Watch {
                    value,
                    at: format!("{}[{i}]", self.at),
                    found,
                });
                let read = visitor.visit_seq(SeqDeserializer::new(rows.by_ref()))?;
                found.borrow_mut().extend(rows.map(|row| row.at));
                Ok(read)
            }
            value => value.deserialize_any(visitor),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.extra(fields);
        self.deserialize_any(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if self.value.is_null() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        mut self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if let Value::Object(o) = &mut self.value
            && o.len() == 1
            && let Some((name, value)) = std::mem::take(o).into_iter().next()
        {
            let (at, found) = (self.key(&name), self.found);
            let holds = Watch { value, at, found };
            return visitor.visit_enum(Variant { name, holds });
        }
        self.value.deserialize_enum(name, variants, visitor)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
        unit unit_struct seq tuple tuple_struct map identifier ignored_any
    }
}

struct Variant<'a> {
    name: String,
    holds: Watch<'a>,
}

impl<'de, 'a> EnumAccess<'de> for Variant<'a> {
    type Error = Error;
    type Variant = Watch<'a>;

    fn variant_seed<S: DeserializeSeed<'de>>(
        self,
        seed: S,
    ) -> Result<(S::Value, Watch<'a>), Error> {
        let name = seed.deserialize(self.name.into_deserializer());
        name.map(|name: S::Value| (name, self.holds))
    }
}

impl<'de> VariantAccess<'de> for Watch<'_> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        self.extra(&[]);
        match self.value {
            Value::Object(_) => Ok(()),
            Value::Array(a) if a.is_empty() => Ok(()),
            value => <()>::deserialize(value),
        }
    }

    fn newtype_variant_seed<S: DeserializeSeed<'de>>(self, seed: S) -> Result<S::Value, Error> {
        seed.deserialize(self)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_struct("", fields, visitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Agent, route::Purpose};
    use serde_json::json;

    #[test]
    fn a_key_no_struct_has_is_found_at_every_depth() {
        let agent = json!({
            "name": "Kai", "agent": "a", "fuse": 1, "env": { "ANY": "x" },
            "blocks": "show", "sites": ["old"], "who_can_message": "anyone",
            "mail": { "on": true, "fuse": 1 },
            "heartbeat": { "on": true, "per_day": 3, "when": "0 9 * * *" },
            "mcp": [{ "server": "gh" }, { "server": "gl", "tool": ["read"] }]
        });
        let whole = serde_json::from_value::<Agent>(agent.clone()).unwrap();
        assert_eq!(whole.heartbeat.unwrap().per_day.unwrap().0, 3);
        let mut found = unknown_keys::<Agent>(agent).unwrap();
        found.sort();
        assert_eq!(found, ["fuse", "mail.fuse", "mcp[1].tool"]);
    }

    #[test]
    fn every_key_an_agent_saves_is_known() {
        let saved = serde_json::to_value(Agent::default()).unwrap();
        assert_eq!(unknown_keys::<Agent>(saved).unwrap(), [""; 0]);
    }

    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "only read to look for keys")]
    enum Shape {
        Dot,
        One(Purpose),
        Two(u8, Purpose),
        Named { a: u8 },
    }

    #[test]
    fn a_variant_is_looked_into_and_a_value_it_cannot_read_is_an_error() {
        let purpose = json!({ "role": "r", "use": "u", "fuse": 1 });
        for (shape, keys) in [
            (json!("Dot"), vec![]),
            (json!({ "Dot": null }), vec![]),
            (json!({ "Dot": {} }), vec![]),
            (json!({ "Dot": [] }), vec![]),
            (json!({ "Dot": { "x": 1 } }), vec!["Dot.x"]),
            (json!({ "One": purpose }), vec!["One.fuse"]),
            (
                json!({ "Two": [1, purpose, 3] }),
                vec!["Two[1].fuse", "Two[2]"],
            ),
            (json!({ "Named": { "a": 1, "b": 2 } }), vec!["Named.b"]),
        ] {
            assert_eq!(unknown_keys::<Shape>(shape).unwrap(), keys);
        }
        for bad in [
            json!({ "Dot": 1 }),
            json!({ "Dot": [1] }),
            json!({ "New": {} }),
            json!(1),
        ] {
            assert!(unknown_keys::<Shape>(bad).is_err());
        }
    }
}
