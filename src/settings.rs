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
    /// Grades of the augments on offer.
    pub augments: bool,
    /// Everything that was read, for tests.
    pub readings: bool,
    /// The overlay shows up on screenshots. It then hides from itself what is
    /// behind the window.
    pub shots: bool,
    /// Where the window was dragged to.
    pub place: Option<[i32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            comp: None,
            asked: Vec::new(),
            plan: true,
            advice: true,
            rivals: true,
            augments: true,
            readings: false,
            shots: false,
            place: None,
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
        let place = |axis: usize| i32::try_from(data["place"][axis].as_i64()?).ok();
        Self {
            comp: data["comp"].as_str().map(str::to_owned),
            asked: texts(&data["asked"]),
            plan: switch("plan", default.plan),
            advice: switch("advice", default.advice),
            rivals: switch("rivals", default.rivals),
            augments: switch("augments", default.augments),
            readings: switch("readings", default.readings),
            shots: switch("shots", default.shots),
            place: place(0).zip(place(1)).map(<[i32; 2]>::from),
        }
    }

    fn data(&self) -> Value {
        json!({
            "comp": self.comp,
            "asked": self.asked,
            "plan": self.plan,
            "advice": self.advice,
            "rivals": self.rivals,
            "augments": self.augments,
            "readings": self.readings,
            "shots": self.shots,
            "place": self.place,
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
            shots: true,
            place: Some([-1200, 40]),
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&chosen.data()), chosen);
        assert_eq!(Settings::parse(&json!({ "plan": 3 })), Settings::default());
    }
}
