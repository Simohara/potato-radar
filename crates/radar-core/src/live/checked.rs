//! A JSON text read for its errors alone. The reference parses the battle results (packet 0x22, some 150 KB) and
//! keeps nothing of them; neither does the decoder, which only has to fail where the reference fails. `Checked`
//! takes the text through the same parser `serde_json::Value` does, value by value, and builds nothing.
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

pub(super) struct Checked;

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Visit)
    }
}

struct Visit;

/// Everything `serde_json::Value`'s own visitor takes, no more: a parser that hands over anything else fails here too.
impl<'de> Visitor<'de> for Visit {
    type Value = Checked;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("any valid JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_str<E>(self, _: &str) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_unit<E>(self) -> Result<Checked, E> {
        Ok(Checked)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Checked, A::Error> {
        while seq.next_element::<Checked>()?.is_some() {}
        Ok(Checked)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Checked, A::Error> {
        while map.next_key::<Checked>()?.is_some() {
            map.next_value::<Checked>()?;
        }
        Ok(Checked)
    }
}

#[cfg(test)]
mod tests {
    use super::Checked;

    /// Fails, and with the same words, exactly where `serde_json::Value` does.
    #[test]
    fn checked_fails_where_value_fails() {
        let deep = |n: usize, close: bool| format!("{}{}", "[".repeat(n), if close { "]".repeat(n) } else { String::new() }).into_bytes();
        let maps = |n: usize| format!("{}1{}", r#"{"a":"#.repeat(n), "}".repeat(n)).into_bytes();
        let mut texts: Vec<Vec<u8>> = [
            r#"{"a":[1,-2,3.5,1e300,true,false,null,"x\n\u00e9\ud83d\ude00"],"b":{"c":{}},"a":2}"#,
            "", " ", "null", " [ ] ", "{}", "nul", "tru", "-", "01", "1.", "1e", "1e999", "-1e999", "1e-999", "123456789012345678901234567890",
            "-123456789012345678901234567890", "18446744073709551615", "18446744073709551616", "-9223372036854775809", "0.1e1x", "[1,]", "[1 2]",
            "{\"a\":1,}", "{\"a\" 1}", "{1:2}", "{null:1}", "{\"a\":}", "[1]x", "[1] [2]", "\"abc", "\"\\x\"", "\"\\ud800\"", "\"\\ud800\\u0041\"",
            "\"\\udc00\"", "\"a\tb\"", "\"\\u12\"", "[\"a\",{\"b\":[\"\\ud800\"]}]", "{\"\\ud800\":1}", "{\"a\tb\":1}", "\u{feff}[]", "[1e400]",
        ]
        .iter()
        .map(|t| t.as_bytes().to_vec())
        .collect();
        texts.extend([b"\"\xff\"".to_vec(), b"{\"\xff\":1}".to_vec(), b"[\"\xc3\x28\"]".to_vec(), b"\xff".to_vec(), b"[1,\x00]".to_vec(), b"\"a\x00b\"".to_vec()]);
        for n in [1, 126, 127, 128, 129, 200] {
            texts.extend([deep(n, true), deep(n, false), maps(n)]);
        }
        let mut failed = 0;
        for text in &texts {
            let value = serde_json::from_slice::<serde_json::Value>(text).map(drop).map_err(|e| e.to_string());
            let checked = serde_json::from_slice::<Checked>(text).map(drop).map_err(|e| e.to_string());
            assert_eq!(checked, value, "{}", String::from_utf8_lossy(text));
            failed += usize::from(value.is_err());
        }
        assert!(failed > 20 && texts.len() - failed > 8, "{failed} of {} fail", texts.len());
    }
}
