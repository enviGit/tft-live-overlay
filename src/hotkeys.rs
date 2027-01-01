//! The key that sells a champion, as the game itself has written it down. Its
//! file holds only the hotkeys that the player has changed, so a missing file
//! or line means the key that everybody starts with. The file is only read, and
//! nothing but that one line is looked at.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use memchr::memmem;

/// In the folder of the game, next to the one with the logs.
const FILE: &str = "SaveGames/EnhancedInputUserSettings.sav";
/// The file has less than 3 KB.
const MAX: u64 = 1 << 20;
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// What the game calls selling, with the zero at the end of every text.
const SELL: &[u8] = b"IA_SellActor\0";
/// The key that sells until the player chooses another one.
const USUAL: &str = "E";
/// Stands where a hotkey has no key.
const NOTHING: &str = "None";

/// Keys that are in the same place on every keyboard, as the game and as
/// Windows call them. The others are shown, but the program does not know when
/// they are pressed.
const KNOWN: [(&str, u8); 52] = [
    ("Zero", 0x30),
    ("One", 0x31),
    ("Two", 0x32),
    ("Three", 0x33),
    ("Four", 0x34),
    ("Five", 0x35),
    ("Six", 0x36),
    ("Seven", 0x37),
    ("Eight", 0x38),
    ("Nine", 0x39),
    ("BackSpace", 0x08),
    ("Tab", 0x09),
    ("Enter", 0x0D),
    ("CapsLock", 0x14),
    ("SpaceBar", 0x20),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("NumPadZero", 0x60),
    ("NumPadOne", 0x61),
    ("NumPadTwo", 0x62),
    ("NumPadThree", 0x63),
    ("NumPadFour", 0x64),
    ("NumPadFive", 0x65),
    ("NumPadSix", 0x66),
    ("NumPadSeven", 0x67),
    ("NumPadEight", 0x68),
    ("NumPadNine", 0x69),
    ("F1", 0x70),
    ("F2", 0x71),
    ("F3", 0x72),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F7", 0x76),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("LeftShift", 0xA0),
    ("RightShift", 0xA1),
    ("LeftControl", 0xA2),
    ("RightControl", 0xA3),
    ("LeftAlt", 0xA4),
    ("RightAlt", 0xA5),
];

pub struct Hotkeys {
    path: Option<PathBuf>,
    written: Option<SystemTime>,
    looked: Option<Instant>,
    /// The key that sells, as the game calls it. None when there is none.
    sells: Option<String>,
}

impl Hotkeys {
    /// `logs` is the folder with the logs of the game.
    pub fn new(logs: Option<&Path>) -> Self {
        let mut new = Self {
            path: logs.and_then(Path::parent).map(|folder| folder.join(FILE)),
            written: None,
            looked: None,
            sells: Some(USUAL.into()),
        };
        new.follow(Instant::now());
        new
    }

    /// Reads the file again when the game has changed it. Returns whether
    /// another key sells now.
    pub fn follow(&mut self, now: Instant) -> bool {
        let is_early = |looked| now.duration_since(looked) < LOOK_EVERY;
        if self.looked.is_some_and(is_early) {
            return false;
        }
        self.looked = Some(now);
        let Some(path) = &self.path else {
            return false;
        };
        let Ok(info) = fs::metadata(path) else {
            return false;
        };
        let written = info.modified().ok();
        if written == self.written || info.len() > MAX {
            return false;
        }
        let Ok(data) = fs::read(path) else {
            return false;
        };
        self.written = written;
        let sells = sells(&data);
        let changed = sells != self.sells;
        self.sells = sells;
        changed
    }

    /// The number that Windows has for the key that sells.
    pub fn code(&self) -> Option<u8> {
        code(self.sells.as_deref()?)
    }

    /// The key that sells in words.
    pub fn name(&self) -> Option<String> {
        self.sells.as_deref().map(words)
    }
}

/// What sells by the content of the file.
fn sells(data: &[u8]) -> Option<String> {
    let places = memmem::find_iter(data, SELL);
    let mut keys = places.filter_map(|at| text(&data[at + SELL.len()..]));
    let first = keys.next().unwrap_or(USUAL);
    // An action can have a second key.
    let mut keys = std::iter::once(first).chain(keys);
    keys.find(|key| *key != NOTHING).map(ToOwned::to_owned)
}

/// A text in the way of the Unreal Engine: how long it is, then the letters and
/// a zero.
fn text(data: &[u8]) -> Option<&str> {
    let (length, rest) = data.split_first_chunk::<4>()?;
    let length = usize::try_from(i32::from_le_bytes(*length)).ok()?;
    let letters = rest.get(..length)?.strip_suffix(&[0])?;
    let text = std::str::from_utf8(letters).ok()?;
    let is_name = !text.is_empty() && text.bytes().all(|one| one.is_ascii_alphanumeric());
    is_name.then_some(text)
}

fn code(name: &str) -> Option<u8> {
    if let [letter @ b'A'..=b'Z'] = name.as_bytes() {
        return Some(*letter);
    }
    let known = KNOWN.iter().find(|(known, _)| *known == name);
    known.map(|(_, code)| *code)
}

/// "LeftShift" is "Left Shift", and "One" is the key with the 1.
fn words(name: &str) -> String {
    if let Some(digit @ b'0'..=b'9') = code(name) {
        return char::from(digit).to_string();
    }
    let mut words = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && words.ends_with(|last: char| last.is_ascii_lowercase()) {
            words.push(' ');
        }
        words.push(letter);
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hotkeys as the game writes them: the action, its key, two more texts and
    /// six zeros.
    fn file(hotkeys: &[(&str, &str)]) -> Vec<u8> {
        let mut data = b"GVAS".to_vec();
        for (action, key) in hotkeys {
            for text in [*action, *key, NOTHING, NOTHING] {
                data.extend((text.len() as u32 + 1).to_le_bytes());
                data.extend(text.as_bytes());
                data.push(0);
            }
            data.extend([0; 6]);
        }
        data
    }

    #[test]
    fn the_game_says_which_key_sells() {
        let changed = [
            ("IA_Stop", "None"),
            ("IA_PurchaseShopReroll", "R"),
            ("IA_PurchaseExp", "E"),
            ("IA_SellActor", "S"),
        ];
        assert_eq!(sells(&file(&changed)).as_deref(), Some("S"));
        // Only changed hotkeys are in the file.
        assert_eq!(sells(&file(&changed[..3])).as_deref(), Some(USUAL));
        assert_eq!(sells(b"").as_deref(), Some(USUAL));
        assert_eq!(sells(&file(&[("IA_SellActor", "None")])), None);
        let two = [("IA_SellActor", "None"), ("IA_SellActor", "F4")];
        assert_eq!(sells(&file(&two)).as_deref(), Some("F4"));
        // Cut off in the middle of the key.
        let whole = file(&[("IA_SellActor", "LeftShift")]);
        assert_eq!(sells(&whole[..26]).as_deref(), Some(USUAL));
    }

    #[test]
    fn keys_have_a_number_and_a_name() {
        let all = ["S", "One", "LeftShift", "NumPadTwo", "Semicolon"];
        let codes = all.map(code);
        let known = [Some(b'S'), Some(b'1'), Some(0xA0), Some(0x62), None];
        assert_eq!(codes, known);
        let names = all.map(words);
        assert_eq!(names, ["S", "1", "Left Shift", "Num Pad Two", "Semicolon"]);
    }

    #[test]
    fn a_new_key_is_noticed() {
        let folder = std::env::temp_dir().join(format!("tft-live-keys-{}", std::process::id()));
        fs::create_dir_all(folder.join("SaveGames")).unwrap();
        let mut hotkeys = Hotkeys::new(Some(&folder.join("Logs")));
        assert_eq!(hotkeys.code(), Some(b'E'));
        fs::write(folder.join(FILE), file(&[("IA_SellActor", "S")])).unwrap();
        let now = Instant::now();
        // It is not looked at all the time.
        assert!(!hotkeys.follow(now));
        assert!(hotkeys.follow(now + LOOK_EVERY));
        assert_eq!(
            (hotkeys.code(), hotkeys.name()),
            (Some(b'S'), Some("S".into()))
        );
        assert!(!hotkeys.follow(now + 2 * LOOK_EVERY));
        fs::remove_dir_all(folder).unwrap();
    }
}
