//! The titles that plugins write in English, in the language of the person: only the texts that are
//! shown are asked for, through `POST /api/words`, which takes 4 KB at most.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

/// The most texts that are asked for in all, so that the memory stays small.
pub(crate) const MOST: usize = 400;
const BODY: usize = 3000;

/// Request bodies for the wanted texts, `(plugin, text)`, each under 4 KB.
pub(crate) fn bodies(language: &str, wanted: &[(String, String)]) -> Vec<String> {
    let mut all = Vec::new();
    let mut group: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut size = 0;
    let finish = |group: &mut BTreeMap<&str, Vec<&str>>, all: &mut Vec<String>| {
        if group.is_empty() {
            return;
        }
        let words: Map<String, Value> = std::mem::take(group)
            .into_iter()
            .map(|(plugin, texts)| (plugin.to_owned(), json!(texts)))
            .collect();
        all.push(json!({ "language": language, "words": words }).to_string());
    };
    for (plugin, text) in wanted {
        let cost = text.len() + plugin.len() + 16;
        if cost > BODY {
            continue;
        }
        if size + cost > BODY {
            finish(&mut group, &mut all);
            size = 0;
        }
        group.entry(plugin).or_default().push(text);
        size += cost;
    }
    finish(&mut group, &mut all);
    all
}

/// The translations in an answer: English text and its text in the language.
pub(crate) fn answers(body: &[u8]) -> Vec<(String, String)> {
    let Ok(Value::Object(plugins)) = serde_json::from_slice::<Value>(body) else {
        return Vec::new();
    };
    plugins
        .into_iter()
        .filter_map(|(_, texts)| match texts {
            Value::Object(texts) => Some(texts),
            _ => None,
        })
        .flatten()
        .filter_map(|(english, other)| match other {
            Value::String(other) if !other.is_empty() && other.len() <= 240 => {
                Some((english, other))
            }
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(plugin: &str, text: &str) -> (String, String) {
        (plugin.to_owned(), text.to_owned())
    }

    #[test]
    fn texts_are_grouped_by_plugin_and_fit_in_four_kilobytes() {
        let wanted = vec![
            pair("lamps", "Lamp"),
            pair("lamps", "Bulb"),
            pair("hue", "Room"),
        ];
        let sent = bodies("pl", &wanted);
        assert_eq!(sent.len(), 1);
        let value: Value = serde_json::from_str(&sent[0]).expect("json");
        assert_eq!(value["language"], "pl");
        assert_eq!(value["words"]["lamps"], json!(["Lamp", "Bulb"]));
        let many: Vec<_> = (0..300)
            .map(|n| pair("hue", &format!("Room number {n}")))
            .collect();
        let sent = bodies("pl", &many);
        assert!(sent.len() > 1);
        assert!(sent.iter().all(|body| body.len() < 4096));
        let total: usize = sent
            .iter()
            .map(|body| {
                serde_json::from_str::<Value>(body).expect("json")["words"]["hue"]
                    .as_array()
                    .map_or(0, Vec::len)
            })
            .sum();
        assert_eq!(total, 300);
    }

    #[test]
    fn a_text_that_is_too_long_is_not_asked() {
        assert!(bodies("pl", &[pair("hue", &"x".repeat(5000))]).is_empty());
    }

    #[test]
    fn the_answer_is_flat_and_odd_parts_are_left_out() {
        let body =
            br#"{"lamps":{"Lamp":"Lampa","Bulb":""},"odd":5,"hue":{"Room":"Pok\u00f3j","N":3}}"#;
        let mut got = answers(body);
        got.sort();
        assert_eq!(got, vec![pair("Lamp", "Lampa"), pair("Room", "Pokój")]);
        assert!(answers(b"[1]").is_empty());
        assert!(answers(b"nonsense").is_empty());
    }
}
