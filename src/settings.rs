//! What the player chose, kept next to the program.

use std::{fs, path::PathBuf};

use serde_json::{Value, json};

use crate::names::texts;

/// Next to the program, where the report is as well.
pub fn beside(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(name))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// See `Comp::key`.
    pub comp: Option<String>,
    /// Ids of locked champions to help with.
    pub asked: Vec<String>,
    /// The plan on the hexes of the board.
    pub plan: bool,
    /// Marks on the cards of the shop, and what to buy and unlock.
    pub advice: bool,
    /// The other players and the chance to win.
    pub rivals: bool,
    /// Everything that was read, for tests.
    pub readings: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            comp: None,
            asked: Vec::new(),
            plan: true,
            advice: true,
            rivals: true,
            readings: false,
        }
    }
}

const FILE: &str = "tft-live-ustawienia.json";

impl Settings {
    pub fn load() -> Self {
        let text = beside(FILE).and_then(|path| fs::read(path).ok());
        let data = text.and_then(|text| serde_json::from_slice(&text).ok());
        Self::parse(&data.unwrap_or_default())
    }

    fn parse(data: &Value) -> Self {
        let default = Self::default();
        let switch = |key: &str, default: bool| data[key].as_bool().unwrap_or(default);
        Self {
            comp: data["comp"].as_str().map(str::to_owned),
            asked: texts(&data["asked"]),
            plan: switch("plan", default.plan),
            advice: switch("advice", default.advice),
            rivals: switch("rivals", default.rivals),
            readings: switch("readings", default.readings),
        }
    }

    fn data(&self) -> Value {
        json!({
            "comp": self.comp,
            "asked": self.asked,
            "plan": self.plan,
            "advice": self.advice,
            "rivals": self.rivals,
            "readings": self.readings,
        })
    }

    pub fn save(&self) {
        if let Some(path) = beside(FILE) {
            let _ = fs::write(path, format!("{:#}\n", self.data()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_and_gaps_are_filled() {
        let chosen = Settings {
            comp: Some("BunnyMuffins/Test".into()),
            asked: vec!["DA_Pyke19".into()],
            rivals: false,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&chosen.data()), chosen);
        assert_eq!(Settings::parse(&json!({ "plan": 3 })), Settings::default());
    }
}
