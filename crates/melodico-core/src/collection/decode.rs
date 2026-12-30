//! Preserve JSON semantics without letting a later property hide an earlier one.
use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use std::fmt;

use super::Error;

struct Node<'a> {
    remaining: &'a mut usize,
    depth: u8,
}

impl Node<'_> {
    fn child(&mut self) -> Node<'_> {
        Node {
            remaining: self.remaining,
            depth: self.depth + 1,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = Value;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        if self.depth > 16 || *self.remaining == 0 {
            *self.remaining = 0;
            return Err(D::Error::custom("document limit"));
        }
        *self.remaining -= 1;
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut entries: A) -> Result<Value, A::Error> {
        let mut map = Map::new();
        while let Some(key) = entries.next_key::<String>()? {
            if map.contains_key(&key) {
                return Err(A::Error::custom("duplicate key"));
            }
            map.insert(key, entries.next_value_seed(self.child())?);
        }
        Ok(Value::Object(map))
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut entries: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = entries.next_element_seed(self.child())? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(v.into())
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(v.into())
    }
}

pub(super) fn read(bytes: &[u8]) -> Result<Value, Error> {
    let mut remaining = 200_000;
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let doc = Node {
        remaining: &mut remaining,
        depth: 0,
    }
    .deserialize(&mut d)
    .map_err(|_| {
        if remaining == 0 {
            Error::TooComplex
        } else {
            Error::InvalidJson
        }
    })?;
    d.end().map_err(|_| Error::InvalidJson)?;
    Ok(doc)
}
