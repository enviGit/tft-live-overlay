//! Names of champions and items, and finding a champion in text from the screen.

use std::collections::BTreeMap;

use serde_json::Value;

const EMBEDDED: &str = include_str!("../data/names.json");
/// How alike a misread name has to be.
const MIN_SCORE: f64 = 0.75;

pub struct Champion {
    pub id: String,
    pub name: String,
    spellings: Vec<String>,
}

pub struct Names {
    pub champions: Vec<Champion>,
    items: BTreeMap<String, String>,
    /// XP needed to leave level 1, 2 and so on.
    pub xp: Vec<u32>,
}

impl Names {
    pub fn embedded() -> Self {
        let data: Value = serde_json::from_str(EMBEDDED).unwrap_or_default();
        let list = |key: &str| data[key].as_array().cloned().unwrap_or_default();
        let champions = list("champions")
            .iter()
            .filter_map(|entry| {
                let name = entry["name"].as_str()?;
                let local = entry["pl"].as_str();
                Some(Champion {
                    id: entry["id"].as_str()?.to_owned(),
                    name: local.unwrap_or(name).to_owned(),
                    spellings: [Some(name), local]
                        .into_iter()
                        .flatten()
                        .map(normalize)
                        .collect(),
                })
            })
            .collect();
        let items = data["items"].as_object().into_iter().flatten();
        Self {
            champions,
            items: items
                .filter_map(|(id, name)| Some((id.clone(), name.as_str()?.to_owned())))
                .collect(),
            xp: list("xp")
                .iter()
                .filter_map(|need| Some(need.as_u64()? as u32))
                .collect(),
        }
    }

    /// The game's own id, such as "DA_19_Ahri". Unknown ones stay readable.
    pub fn champion(&self, id: &str) -> String {
        let known = self.champions.iter().find(|champion| champion.id == id);
        known.map_or_else(|| tidy(id), |champion| champion.name.clone())
    }

    pub fn item(&self, id: &str) -> String {
        self.items.get(id).cloned().unwrap_or_else(|| tidy(id))
    }

    /// The champion whose name is closest to text read from the screen.
    pub fn closest(&self, text: &str) -> Option<usize> {
        let query = normalize(text);
        let length = query.chars().count();
        if length < 2 {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (at, champion) in self.champions.iter().enumerate() {
            for name in &champion.spellings {
                let score = if *name == query {
                    1.0
                } else if length < 4 || name.chars().count() < 4 {
                    // One wrong letter in a very short name is another name.
                    continue;
                } else {
                    strsim::normalized_levenshtein(name, &query)
                };
                if score >= MIN_SCORE && best.is_none_or(|(_, other)| score > other) {
                    best = Some((at, score));
                }
            }
        }
        best.map(|(at, _)| at)
    }
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// "DA_RenataGlasc19" becomes "Renata Glasc".
fn tidy(id: &str) -> String {
    let last = id
        .split('_')
        .rfind(|part| part.chars().any(char::is_alphabetic))
        .unwrap_or(id);
    let mut out = String::new();
    for c in last.trim_end_matches(|c: char| c.is_ascii_digit()).chars() {
        if c.is_uppercase() && out.ends_with(char::is_lowercase) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_names_are_complete() {
        let names = Names::embedded();
        assert!(names.champions.len() > 60);
        assert!(names.items.len() > 100);
        assert_eq!(names.xp.len(), 9);
        assert!(names.champions.iter().all(|c| !c.name.is_empty()));
    }

    #[test]
    fn ids_become_names() {
        let names = Names::embedded();
        assert_eq!(names.champion("DA_19_Ahri"), "Ahri");
        assert_eq!(names.champion("DA_RenataGlasc99"), "Renata Glasc");
        assert_eq!(names.item("DA_Artifact_NewThing"), "New Thing");
        assert_eq!(names.champion(""), "");
    }

    #[test]
    fn misread_names_are_found_and_noise_is_not() {
        let names = Names::embedded();
        let find = |text: &str| {
            names
                .closest(text)
                .map(|at| names.champions[at].name.clone())
        };
        assert_eq!(find("Ahri").as_deref(), Some("Ahri"));
        assert_eq!(find("Aphe1ios").as_deref(), Some("Aphelios"));
        assert_eq!(find("4"), None);
        assert_eq!(find("Refresh now"), None);
    }
}
