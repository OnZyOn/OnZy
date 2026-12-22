//! Refuse duplicate object keys before serde_json::Value can retain only the last
//! occurrence. Key equality is checked on decoded strings, at each nesting level.
use super::V;
use serde_core::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};

struct Unique(V);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(Reader)
    }
}

struct Reader;
impl<'de> Visitor<'de> for Reader {
    type Value = Unique;
    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JSON with unique keys")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
        let mut out = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if out.contains_key(&key) {
                return Err(A::Error::custom(crate::lang::tr(
                    "Opakovaný klíč v objektu JSON.",
                )));
            }
            out.insert(key, map.next_value::<Unique>()?.0);
        }
        Ok(Unique(V::Object(out)))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
        let mut out = Vec::new();
        while let Some(row) = seq.next_element::<Unique>()? {
            out.push(row.0);
        }
        Ok(Unique(V::Array(out)))
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<Unique, E> {
        Ok(Unique(v.into()))
    }
    fn visit_unit<E: Error>(self) -> Result<Unique, E> {
        Ok(Unique(V::Null))
    }
}
pub(super) fn parse(text: &str) -> serde_json::Result<V> {
    serde_json::from_str::<Unique>(text).map(|v| v.0)
}
pub(super) fn array(text: &str) -> serde_json::Result<Vec<V>> {
    serde_json::from_str::<Vec<Unique>>(text).map(|rows| rows.into_iter().map(|r| r.0).collect())
}

#[test]
fn rejects_ambiguous_values_without_changing_json_types() {
    for bad in [
        r#"{"id":0,"id":1}"#,
        r#"[{"nested":{"qty":4,"\u0071ty":3}}]"#,
        r#"{"a":1}{}"#,
    ] {
        assert!(parse(bad).is_err());
    }
    let input =
        r#"[{"a":1,"A":2,"b":{"a":3}},{"a":null},true,false,1e2,-1,18446744073709551615,"Řím"]"#;
    assert_eq!(
        parse(input).unwrap(),
        serde_json::from_str::<V>(input).unwrap()
    );
}
