//! What the player chose, kept next to the program.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use windows::{
    Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW},
    core::BOOL,
};

use crate::{
    lang::{LANGUAGES, place},
    names::texts,
    stats::Region,
};

/// Next to the program.
pub fn beside(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(name))
}

/// Everything that is simply on or off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Switch {
    Plan,
    Advice,
    Augments,
    Rivals,
    Lobby,
    Transparency,
    Animations,
    Transitions,
    Shots,
    Updates,
}

/// Keys that may sell in the game. Windows knows them by the same numbers.
pub const KEYS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// Sizes of the panel.
pub const SCALES: [f32; 3] = [0.88, 1.0, 1.16];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// See `Comp::key`.
    pub comp: Option<String>,
    /// Keys of the comps that stay at the top of the lists.
    pub pinned: Vec<String>,
    /// Ids of locked champions to help with.
    pub asked: Vec<String>,
    /// The plan on the hexes of the board.
    pub plan: bool,
    /// Marks on the cards of the shop, and what to buy and unlock.
    pub advice: bool,
    /// The other players and the chance to win.
    pub rivals: bool,
    /// The public profiles of the other players. This one sends their names to
    /// another site.
    pub lobby: bool,
    /// Where the player plays, as `stats::Region` writes it. Empty for what the
    /// Riot Client says.
    pub region: &'static str,
    /// Grades of the augments on offer.
    pub augments: bool,
    /// New versions are installed without asking.
    pub updates: bool,
    /// The overlay shows up on screenshots. It then hides from itself what is
    /// behind the window.
    pub shots: bool,
    /// The game shines through the panel.
    pub transparency: bool,
    /// Switches and buttons move.
    pub animations: bool,
    /// Screens glide from one to the next.
    pub transitions: bool,
    /// The code of one of `LANGUAGES`.
    pub language: &'static str,
    /// Place in `SCALES`.
    pub size: usize,
    /// The first steps and the plan in one line each.
    pub compact: bool,
    /// Only a narrow bar with the most important numbers.
    pub small: bool,
    /// Every rival with the chance to win, not only the average.
    pub every_rival: bool,
    /// The key that sells a champion in the game, one of `KEYS`. None for the
    /// one that the game itself has.
    pub sell_key: Option<u8>,
    /// Where the window was dragged to.
    pub place: Option<[i32; 2]>,
    /// Whether narrow views keep the right edge of the panel in its place.
    pub right: Option<bool>,
}

/// Tips and rivals go against Riot's rules for other programs, so they wait
/// until the player switches them on. A choice that is in the file stays.
impl Default for Settings {
    fn default() -> Self {
        Self {
            comp: None,
            pinned: Vec::new(),
            asked: Vec::new(),
            plan: true,
            advice: false,
            rivals: false,
            lobby: false,
            region: "",
            augments: true,
            updates: true,
            shots: false,
            transparency: true,
            animations: true,
            transitions: true,
            language: LANGUAGES[0].code,
            size: 1,
            compact: false,
            small: false,
            every_rival: false,
            sell_key: None,
            place: None,
            right: None,
        }
    }
}

/// Whether Windows itself animates its windows.
fn windows_animates() -> bool {
    let mut on = BOOL::from(true);
    let answer = Some((&raw mut on).cast());
    // SAFETY: `on` outlives the call, which writes a BOOL.
    let asked =
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, answer, Default::default()) };
    asked.is_err() || on.as_bool()
}

/// Writes a file so that a crash leaves either the old or the new one.
fn replace(path: &Path, text: &str) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = fs::File::create(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    // Another program may hold the old one open without letting it go.
    fs::rename(&new, path).or_else(|_| {
        fs::write(path, text)?;
        fs::remove_file(&new)
    })
}

const FILE: &str = "tft-live-settings.json";
/// The name that the first versions used.
const OLD_FILE: &str = "tft-live-ustawienia.json";

impl Settings {
    pub fn load() -> Self {
        let read = |name| fs::read(beside(name)?).ok();
        let text = read(FILE).or_else(|| read(OLD_FILE));
        let data = text.map(|text| serde_json::from_slice(&text));
        // The next change would write over it.
        if let (Some(Err(_)), Some(path)) = (&data, beside(FILE)) {
            let _ = fs::copy(&path, path.with_extension("bak"));
        }
        let data = data.and_then(Result::ok);
        let animates = windows_animates();
        let default = Self {
            animations: animates,
            transitions: animates,
            ..Self::default()
        };
        Self::parse(&data.unwrap_or_default(), &default)
    }

    pub fn switch(&mut self, which: Switch) -> &mut bool {
        match which {
            Switch::Plan => &mut self.plan,
            Switch::Advice => &mut self.advice,
            Switch::Augments => &mut self.augments,
            Switch::Rivals => &mut self.rivals,
            Switch::Lobby => &mut self.lobby,
            Switch::Transparency => &mut self.transparency,
            Switch::Animations => &mut self.animations,
            Switch::Transitions => &mut self.transitions,
            Switch::Shots => &mut self.shots,
            Switch::Updates => &mut self.updates,
        }
    }

    /// How much of the match is on show: 0 for everything, 1 for the compact
    /// view and 2 for the bar.
    pub fn view(&self) -> usize {
        if self.small {
            2
        } else {
            usize::from(self.compact)
        }
    }

    /// The bar remembers what it unfolds to.
    pub fn set_view(&mut self, view: usize) {
        self.small = view == 2;
        if !self.small {
            self.compact = view == 1;
        }
    }

    pub fn scale(&self) -> f32 {
        SCALES[self.size.min(SCALES.len() - 1)]
    }

    fn parse(data: &Value, default: &Self) -> Self {
        let switch = |key: &str, default: bool| data[key].as_bool().unwrap_or(default);
        let key = |value: &Value| {
            let key = value.as_str()?.bytes().next()?;
            KEYS.as_bytes().contains(&key).then_some(key)
        };
        let corner = |axis: usize| i32::try_from(data["place"][axis].as_i64()?).ok();
        // The first versions knew only Polish besides English.
        let before = if data["polish"] == true { "pl" } else { "" };
        let language = data["language"].as_str().unwrap_or(before);
        Self {
            comp: data["comp"].as_str().map(str::to_owned),
            pinned: texts(&data["pinned"]),
            asked: texts(&data["asked"]),
            plan: switch("plan", default.plan),
            advice: switch("advice", default.advice),
            rivals: switch("rivals", default.rivals),
            lobby: switch("lobby", default.lobby),
            region: data["region"]
                .as_str()
                .and_then(Region::find)
                .map_or(default.region, |region| region.slug),
            augments: switch("augments", default.augments),
            updates: switch("updates", default.updates),
            shots: switch("shots", default.shots),
            transparency: switch("transparency", default.transparency),
            animations: switch("animations", default.animations),
            transitions: switch("transitions", default.transitions),
            language: LANGUAGES[place(language)].code,
            size: data["size"]
                .as_u64()
                .map_or(default.size, |size| size as usize),
            compact: switch("compact", default.compact),
            small: switch("small", default.small),
            every_rival: switch("every_rival", default.every_rival),
            sell_key: match data.get("sells_with") {
                Some(chosen) => key(chosen),
                // Up to 0.5.0 this was E for everybody who had not chosen one.
                None => key(&data["sell_key"]).filter(|key| *key != b'E'),
            },
            place: corner(0).zip(corner(1)).map(<[i32; 2]>::from),
            right: data["right"].as_bool(),
        }
    }

    fn data(&self) -> Value {
        json!({
            "comp": self.comp,
            "pinned": self.pinned,
            "asked": self.asked,
            "plan": self.plan,
            "advice": self.advice,
            "rivals": self.rivals,
            "lobby": self.lobby,
            "region": self.region,
            "augments": self.augments,
            "updates": self.updates,
            "shots": self.shots,
            "transparency": self.transparency,
            "animations": self.animations,
            "transitions": self.transitions,
            "language": self.language,
            "size": self.size,
            "compact": self.compact,
            "small": self.small,
            "every_rival": self.every_rival,
            "sells_with": self.sell_key.map(|key| char::from(key).to_string()),
            "place": self.place,
            "right": self.right,
        })
    }

    pub fn save(&self) {
        if let Some(path) = beside(FILE) {
            let _ = replace(&path, &format!("{:#}\n", self.data()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_as_a_whole() {
        let name = format!("tft-live-settings-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.json");
        for text in ["one", "two"] {
            replace(&path, text).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_bar_unfolds_to_the_view_before_it() {
        let mut settings = Settings::default();
        for before in [1, 0] {
            settings.set_view(before);
            assert_eq!(settings.view(), before);
            settings.set_view(2);
            assert_eq!(settings.view(), 2);
            settings.small = false;
            assert_eq!(settings.view(), before);
        }
    }

    #[test]
    fn settings_survive_and_gaps_are_filled() {
        let chosen = Settings {
            comp: Some("BunnyMuffins/Test".into()),
            pinned: vec!["TFTAcademy/Test".into()],
            asked: vec!["DA_Pyke19".into()],
            rivals: true,
            region: "eune",
            shots: true,
            transitions: false,
            language: "pl",
            size: 2,
            compact: true,
            small: true,
            place: Some([-1200, 40]),
            right: Some(true),
            sell_key: Some(b'E'),
            ..Settings::default()
        };
        let default = Settings::default();
        assert_eq!(Settings::parse(&chosen.data(), &default), chosen);
        assert_eq!(Settings::parse(&json!({ "plan": 3 }), &default), default);
        assert!(!default.advice && !default.rivals && !default.lobby);
        let odd = Settings::parse(&json!({ "region": "moon" }), &default);
        assert_eq!(odd.region, "");
        // Whoever has them on from an earlier version keeps them.
        let earlier = json!({ "advice": true, "rivals": true });
        let earlier = Settings::parse(&earlier, &default);
        assert!(earlier.advice && earlier.rivals);
        let polish = Settings::parse(&json!({ "polish": true }), &default);
        assert_eq!((default.language, polish.language), ("en", "pl"));
        let odd = Settings::parse(&json!({ "size": 9 }), &default);
        assert_eq!(odd.scale(), SCALES[2]);
        let key = |data| Settings::parse(&data, &default).sell_key;
        assert_eq!(key(json!({ "sells_with": "\u{e9}" })), None);
        assert_eq!(key(json!({ "sells_with": null, "sell_key": "S" })), None);
        assert_eq!(key(json!({ "sell_key": "S" })), Some(b'S'));
        assert_eq!(key(json!({ "sell_key": "E" })), None);
        let mut settings = default;
        *settings.switch(Switch::Animations) ^= true;
        assert!(!settings.animations);
    }
}
