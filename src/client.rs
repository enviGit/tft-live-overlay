//! What the TFT client itself writes to disk while a match runs. Both files are
//! only read. `TFT.log` also holds sign-in data and chat: nothing but the known
//! lines below is looked at. Names of the other players leave this module, but
//! only to be shown. Their Riot IDs do as well, for the public profiles that
//! `stats` reads, and only once the player has switched that on.

use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use memchr::memmem;
use serde_json::Value;

/// Read at once while catching up with a log that is already long.
const CHUNK: usize = 4 << 20;
/// Start of the log, different for every run of the client.
const HEADER: usize = 64;
/// The stats file has about 11 KB.
const MAX_STATS: u64 = 4 << 20;
/// The settings of the Riot Client have less than one.
const MAX_SETTINGS: u64 = 256 << 10;

/// `%LOCALAPPDATA%\TFT\Saved\Logs`, or a folder given for tests.
pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("TFT_LIVE_LOGS") {
        return Some(folder.into());
    }
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&local).join("TFT").join("Saved").join("Logs"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Planning,
    Combat,
}

/// The current match according to the log. No `Debug` on purpose: it holds ids.
#[derive(Default)]
pub struct Match {
    pub running: bool,
    pub queue: Option<u64>,
    pub phase: Option<Phase>,
    /// Counts matches, so that a new one clears what was known before.
    pub number: u32,
    started: Option<SystemTime>,
    game: Option<u64>,
    puuid: Option<String>,
    /// "name#tag" in lower case.
    riot_id: Option<String>,
}

impl Match {
    fn line(&mut self, line: &[u8]) {
        if let Some(state) = after(line, b"Entering LobbyState[ETFTLobbyState::") {
            // The same line comes again when nothing changed.
            if has(line, b"had no side effect") {
                return;
            }
            if state.starts_with(b"InGame]") {
                self.running = true;
                self.phase = None;
                self.number += 1;
                self.started = timestamp(line);
            } else {
                self.end();
            }
        } else if has(line, b"Exiting LobbyState[ETFTLobbyState::InGame]") {
            if !has(line, b"had no side effect") {
                self.end();
            }
        } else if let Some(phase) = after(line, b"Phase[ETFTPhaseType::") {
            // The log names the phase that has just ended.
            if phase.starts_with(b"PlanningDeparture") {
                self.phase = Some(Phase::Combat);
            } else if phase.starts_with(b"CombatDeparture") || phase.starts_with(b"DraftDeparture")
            {
                self.phase = Some(Phase::Planning);
            }
        } else if let Some(name) = after(line, b"Received an updated game name/tag line: ") {
            let name = String::from_utf8_lossy(name);
            self.riot_id = Some(name.trim().to_lowercase());
        } else if has(
            line,
            b"for resource 'lol-gsm-server/v1/gsm/game-update/IN_PROGRESS'",
        ) {
            let game = after(line, b"\"playerCredentials\":{\"gameId\":")
                .or_else(|| after(line, b"payload '{\"id\":"));
            self.game = game.and_then(number);
            self.queue = after(line, b"\"queueId\":").and_then(number);
            self.puuid = after(line, b"\"puuid\":\"")
                .and_then(quoted)
                .or(self.puuid.take());
        } else if has(line, b"for resource 'parties/v1/notifications/tft'") {
            let own = after(line, b"\"player\":{").and_then(|own| after(own, b"\"puuid\":\""));
            self.puuid = own.and_then(quoted).or(self.puuid.take());
        } else if let Some(queue) =
            after(line, b"SetActiveQueue=[").or_else(|| after(line, b"ActiveQueueId=["))
        {
            // Coming back to a match that is already running.
            self.queue = number(queue).or(self.queue);
            self.game = after(line, b"GameId=[").and_then(number).or(self.game);
        }
    }

    fn end(&mut self) {
        self.running = false;
        self.phase = None;
        self.game = None;
        self.queue = None;
    }
}

fn has(line: &[u8], part: &[u8]) -> bool {
    memmem::find(line, part).is_some()
}

fn after<'a>(line: &'a [u8], part: &[u8]) -> Option<&'a [u8]> {
    memmem::find(line, part).map(|at| &line[at + part.len()..])
}

fn number(text: &[u8]) -> Option<u64> {
    let digits = text.iter().take_while(|c| c.is_ascii_digit()).count();
    std::str::from_utf8(&text[..digits]).ok()?.parse().ok()
}

fn quoted(text: &[u8]) -> Option<String> {
    let end = memchr::memchr(b'"', text)?;
    (end > 0).then(|| String::from_utf8_lossy(&text[..end]).into_owned())
}

/// "[2026.11.03-20.14.55:123]" at the start of a line, in UTC.
fn timestamp(line: &[u8]) -> Option<SystemTime> {
    let text = std::str::from_utf8(line.get(1..24)?).ok()?;
    let mut parts = text.split(['.', '-', ':']).map(str::parse::<u64>);
    let mut next = || parts.next()?.ok();
    let (year, month, day) = (next()?, next()?, next()?);
    let (hour, minute, second, ms) = (next()?, next()?, next()?, next()?);
    if year < 1970 || !(1..=12).contains(&month) {
        return None;
    }
    // Days since 1970, counting years from March.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day - 1 - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(UNIX_EPOCH + Duration::from_millis(seconds * 1000 + ms))
}

/// Follows `TFT.log` as it grows.
pub struct Log {
    path: PathBuf,
    file: Option<File>,
    header: Vec<u8>,
    /// A line that is only half written so far.
    rest: Vec<u8>,
    pub current: Match,
}

impl Log {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("TFT.log"),
            file: None,
            header: Vec::new(),
            rest: Vec::new(),
            current: Match::default(),
        }
    }

    /// Takes in everything new. The first call goes through the whole file.
    pub fn follow(&mut self) {
        if self.file.is_none() {
            self.open();
        }
        let Some(file) = &mut self.file else { return };
        let mut buffer = vec![0; 64 << 10];
        loop {
            match file.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => {
                    self.rest.extend_from_slice(&buffer[..count]);
                    // A long log is worth bigger steps.
                    if count == buffer.len() && count < CHUNK {
                        buffer.resize(CHUNK, 0);
                    }
                    let Some(end) = memchr::memrchr(b'\n', &self.rest) else {
                        continue;
                    };
                    for line in self.rest[..end].split(|c| *c == b'\n') {
                        self.current.line(line);
                    }
                    self.rest.drain(..=end);
                }
                Err(_) => {
                    self.file = None;
                    break;
                }
            }
        }
    }

    /// The client renames its log when it starts again. Costs one short read,
    /// so it is enough to call it every few seconds.
    pub fn check_for_new_file(&mut self) {
        let known = self.header.len();
        let same = known > 0
            && read_header(&self.path)
                .is_some_and(|(_, header)| header.get(..known) == Some(&self.header[..]));
        if !same {
            self.file = None;
        }
    }

    fn open(&mut self) {
        let Some((mut file, header)) = read_header(&self.path) else {
            return;
        };
        if header.is_empty() || file.seek(SeekFrom::Start(0)).is_err() {
            return;
        }
        let number = self.current.number;
        self.current = Match {
            number,
            ..Match::default()
        };
        self.rest.clear();
        self.header = header;
        self.file = Some(file);
    }
}

/// Files are opened so that the client can still rename or delete them, which
/// is what the standard library does on Windows.
fn read_header(path: &Path) -> Option<(File, Vec<u8>)> {
    let mut file = File::open(path).ok()?;
    let mut header = Vec::new();
    (&mut file)
        .take(HEADER as u64)
        .read_to_end(&mut header)
        .ok()?;
    Some((file, header))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub id: String,
    pub stars: u8,
    pub items: Vec<String>,
}

/// Items that one champion can wear.
pub const PLACES: usize = 3;
/// They bring two other items every round, which vanish again and belong to
/// nobody. The radiant ones begin the same way.
const GLOVES: &str = "DA_ThiefsGloves";

/// Whether an item takes all places of a champion.
pub fn is_gloves(id: &str) -> bool {
    id.starts_with(GLOVES)
}

/// How many more champions the worn items allow on the board.
pub fn extra_places(units: &[Unit]) -> usize {
    let items = units.iter().flat_map(|unit| &unit.items);
    items.filter(|id| id.starts_with("DA_Tacticians")).count()
}

impl Unit {
    pub fn has_gloves(&self) -> bool {
        self.items.iter().any(|id| is_gloves(id))
    }

    /// How many places for items are taken.
    pub fn worn(&self) -> usize {
        if self.has_gloves() {
            PLACES
        } else {
            self.items.len()
        }
    }
}

/// The player's own line in the stats file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    /// Lives in Tocker's Trials.
    pub hp: i64,
    pub units: Vec<Unit>,
    pub queue: Option<u64>,
}

/// What tells a player from all others in a region. No `Debug` on purpose.
#[derive(Clone, PartialEq, Eq)]
pub struct RiotId {
    pub name: String,
    pub tag: String,
}

/// The region that the Riot Client was set to, from its own settings.
pub fn region() -> Option<String> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let folder = Path::new(&local).join("Riot Games/Riot Client/Config");
    let path = folder.join("RiotClientSettings.yaml");
    if fs::metadata(&path).ok()?.len() > MAX_SETTINGS {
        return None;
    }
    region_of(&fs::read_to_string(path).ok()?)
}

/// The one line that counts: `region: "EUW"`.
fn region_of(settings: &str) -> Option<String> {
    let mut lines = settings.lines().map(str::trim);
    let region = lines.find_map(|line| line.strip_prefix("region:"))?;
    let region = region.trim().trim_matches(['"', '\'']);
    (!region.is_empty()).then(|| region.to_owned())
}

/// Another player. No `Debug` on purpose: the name must not end up in a log.
#[derive(Clone, PartialEq)]
pub struct Player {
    pub name: String,
    /// 0 for those who are out.
    pub hp: i64,
    pub units: Vec<Unit>,
}

/// Everything in the stats file that is of use.
pub struct Table {
    pub own: Own,
    pub others: Vec<Player>,
}

/// Follows `TFTEoGStats.json`, which the client writes again every round.
pub struct Stats {
    path: PathBuf,
    read: Option<SystemTime>,
    /// Everybody else in this match, as soon as the client knows them.
    pub names: Vec<RiotId>,
}

impl Stats {
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join("TFTEoGStats.json"),
            read: None,
            names: Vec::new(),
        }
    }

    /// The state of all players when the file has changed.
    pub fn follow(&mut self, current: &Match) -> Option<Table> {
        let info = fs::metadata(&self.path).ok()?;
        let written = info.modified().ok()?;
        if self.read == Some(written) || info.len() > MAX_STATS {
            return None;
        }
        // Still from the match before.
        if current.started.is_some_and(|started| written < started) {
            return None;
        }
        // Half written files do not parse and are tried again.
        let data: Value = serde_json::from_slice(&fs::read(&self.path).ok()?).ok()?;
        self.read = Some(written);
        if self.names.is_empty() {
            self.names = names(&data, current);
        }
        let (own, others) = players(&data, current)?;
        Some(Table { own, others })
    }
}

/// The lines of all players and the place of the own one. None when the file
/// belongs to another match.
fn table<'a>(data: &'a Value, current: &Match) -> Option<(&'a [Value], usize)> {
    if let (Some(expected), Some(found)) = (current.game, data["gameId"].as_u64())
        && expected != found
    {
        return None;
    }
    let players = data["statsBlock"]["players"].as_array()?;
    let is_me = |player: &Value| {
        let text = |key: &str| player[key].as_str().unwrap_or_default();
        if let Some(puuid) = &current.puuid
            && text("PUUID") == puuid
        {
            return true;
        }
        let riot_id = format!("{}#{}", text("riotIdGameName"), text("riotIdTagLine"));
        current.riot_id.as_deref() == Some(&riot_id.to_lowercase())
    };
    let place = players.iter().position(is_me);
    let place = place.or((players.len() == 1).then_some(0))?;
    Some((players, place))
}

/// The Riot IDs of the others.
fn names(data: &Value, current: &Match) -> Vec<RiotId> {
    let Some((players, own)) = table(data, current) else {
        return Vec::new();
    };
    let others = players.iter().enumerate().filter(|(at, _)| *at != own);
    let id = |(_, player): (usize, &Value)| {
        let text = |key: &str| {
            let text = player[key].as_str().filter(|text| !text.is_empty());
            text.map(str::to_owned)
        };
        let (name, tag) = (text("riotIdGameName")?, text("riotIdTagLine")?);
        Some(RiotId { name, tag })
    };
    others.filter_map(id).collect()
}

/// The player's own line, and the others.
fn players(data: &Value, current: &Match) -> Option<(Own, Vec<Player>)> {
    let (players, place) = table(data, current)?;
    let me = &players[place];
    let hp = me["health"].as_i64()?;
    let units = units(me);
    let others = players.iter().enumerate().filter(|(at, _)| *at != place);
    let others = others.map(|(_, player)| Player {
        name: player["riotIdGameName"].as_str().unwrap_or("?").to_owned(),
        hp: player["health"].as_i64().unwrap_or(0).max(0),
        units: self::units(player),
    });
    // Everyone has -1 before the first round.
    (hp != -1 || !units.is_empty()).then(|| {
        let own = Own {
            hp: hp.max(0),
            units,
            queue: data["queueId"].as_u64(),
        };
        (own, others.collect())
    })
}

fn units(player: &Value) -> Vec<Unit> {
    let pieces = player["boardPieces"].as_array().into_iter().flatten();
    pieces
        .filter_map(|piece| {
            let items = piece["itemNames"].as_array().into_iter().flatten();
            let mut unit = Unit {
                id: piece["championName"].as_str()?.to_owned(),
                stars: piece["starLevel"].as_u64()?.min(4) as u8,
                items: items
                    .filter_map(|item| Some(item.as_str()?.to_owned()))
                    .collect(),
            };
            if unit.has_gloves() {
                unit.items.retain(|id| is_gloves(id));
            }
            Some(unit)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;

    const START: &str =
        "[2026.11.03-20.14.55:123][  1]LogTFT: Entering LobbyState[ETFTLobbyState::InGame]";

    fn log(lines: &[&str]) -> Match {
        let mut current = Match::default();
        for line in lines {
            current.line(line.as_bytes());
        }
        current
    }

    fn stats(players: Value) -> Value {
        json!({ "gameId": 77, "queueId": 1220, "statsBlock": { "players": players } })
    }

    #[test]
    fn a_match_starts_changes_phase_and_ends() {
        let mut current = log(&[
            "x RMS for resource 'lol-gsm-server/v1/gsm/game-update/IN_PROGRESS' payload '{\"id\":77,\"queueId\":1220,\"playerCredentials\":{\"gameId\":77,\"puuid\":\"me-me\"}}'",
            START,
            "[x]LogTFT: Entering LobbyState[ETFTLobbyState::InGame] had no side effect",
        ]);
        assert!(current.running);
        assert_eq!((current.queue, current.number), (Some(1220), 1));
        assert_eq!(current.phase, None);
        current.line(
            b"[x]Scheduled phase garbage collection / Phase[ETFTPhaseType::PlanningDeparture]",
        );
        assert_eq!(current.phase, Some(Phase::Combat));
        current
            .line(b"[x]Scheduled phase garbage collection / Phase[ETFTPhaseType::CombatDeparture]");
        assert_eq!(current.phase, Some(Phase::Planning));
        current.line(b"[x]LogTFT: Exiting LobbyState[ETFTLobbyState::InGame]");
        assert!(!current.running);
        assert_eq!(current.queue, None);
    }

    /// From a real match: a Void Staff that the gloves of Olaf had rolled was
    /// meant to go to Twisted Fate.
    #[test]
    fn what_the_gloves_roll_is_no_item() {
        let piece = |items: &[&str]| json!({ "championName": "DA_Olaf19", "starLevel": 1, "itemNames": items });
        let player = json!({ "boardPieces": [
            piece(&["DA_VoidStaff", "DA_ThiefsGloves", "DA_RedBuff"]),
            piece(&["DA_ThiefsGlovesRadiant", "DA_VoidStaff"]),
            piece(&["DA_VoidStaff"]),
        ] });
        let found = units(&player);
        let items: Vec<_> = found.iter().map(|unit| unit.items.join(" ")).collect();
        assert_eq!(
            items,
            ["DA_ThiefsGloves", "DA_ThiefsGlovesRadiant", "DA_VoidStaff"]
        );
        let worn: Vec<_> = found.iter().map(Unit::worn).collect();
        assert_eq!(worn, [3, 3, 1]);
    }

    #[test]
    fn coming_back_to_a_match_gives_its_queue() {
        let current =
            log(&["[x] Found GameId=[77] that we can reconnect to. SetActiveQueue=[1100]"]);
        assert_eq!((current.game, current.queue), (Some(77), Some(1100)));
    }

    #[test]
    fn times_of_the_log_are_utc() {
        let seconds = |line: &[u8]| {
            let since = timestamp(line)?.duration_since(UNIX_EPOCH).ok()?;
            Some(since.as_millis())
        };
        assert_eq!(seconds(b"[1970.01.02-00.00.01:005]"), Some(86_401_005));
        assert_eq!(seconds(START.as_bytes()), Some(1_793_736_895_123));
        assert_eq!(seconds(b"Log file open, 11/03/26 20:14"), None);
        assert_eq!(seconds(b""), None);
    }

    #[test]
    fn the_own_line_and_the_others_are_told_apart() {
        let players = json!([
            { "PUUID": "other", "health": 40, "boardPieces": [{ "championName": "DA_Vi19", "starLevel": 3, "itemNames": [] }] },
            { "PUUID": "me-me", "health": 82, "boardPieces": [{ "championName": "DA_19_Ahri", "starLevel": 2, "itemNames": ["DA_AdaptiveHelm"] }] },
        ]);
        let mut current = Match {
            puuid: Some("me-me".into()),
            game: Some(77),
            ..Match::default()
        };
        let (found, others) = super::players(&stats(players.clone()), &current).unwrap();
        assert_eq!((found.hp, found.queue), (82, Some(1220)));
        assert_eq!(found.units.len(), 1);
        assert_eq!(found.units[0].id, "DA_19_Ahri");
        assert_eq!(others.len(), 1);
        assert_eq!((others[0].hp, others[0].units[0].stars), (40, 3));
        assert_eq!(others[0].name, "?");
        // Unknown player: nothing is better than someone else's board.
        current.puuid = None;
        assert!(super::players(&stats(players.clone()), &current).is_none());
        // A file of another match.
        current.puuid = Some("me-me".into());
        current.game = Some(78);
        assert!(super::players(&stats(players), &current).is_none());
    }

    #[test]
    fn a_name_works_too_and_so_does_a_single_player() {
        let me = json!({ "riotIdGameName": "Some One", "riotIdTagLine": "EUNE", "health": 3 });
        let current =
            log(&["[x]RGIOPIdentity: Received an updated game name/tag line: Some One#EUNE\r"]);
        let other = json!({ "riotIdGameName": "Else", "riotIdTagLine": "EUW", "health": 9 });
        let both = stats(json!([other.clone(), me]));
        let (me, others) = players(&both, &current).unwrap();
        assert_eq!((me.hp, others.len(), &*others[0].name), (3, 1, "Else"));
        let alone = players(&stats(json!([other])), &Match::default()).unwrap();
        assert_eq!((alone.0.hp, alone.1.len()), (9, 0));
        let waiting = json!([{ "health": -1, "boardPieces": [] }]);
        assert!(players(&stats(waiting), &Match::default()).is_none());
        // The others are known before anybody has lives.
        let before = json!([
            { "riotIdGameName": "Some One", "riotIdTagLine": "EUNE", "health": -1 },
            { "riotIdGameName": "Else", "riotIdTagLine": "EUW", "health": -1 },
            { "riotIdGameName": "Hidden", "riotIdTagLine": "", "health": -1 },
        ]);
        let found = names(&stats(before), &current);
        assert!(found.len() == 1 && found[0].name == "Else" && found[0].tag == "EUW");
    }

    #[test]
    fn the_region_is_a_single_line_of_the_settings() {
        let settings =
            "install:\n    globals:\n        locale: \"pl_PL\"\n        region: \"EUNE\"\n";
        assert_eq!(region_of(settings).as_deref(), Some("EUNE"));
        assert_eq!(region_of("install:\n    region:\n"), None);
    }

    #[test]
    fn the_log_is_followed_across_half_lines_and_a_new_file() {
        let folder = std::env::temp_dir().join(format!("tft-live-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("TFT.log");
        fs::write(&path, format!("Log file open, one\r\n{}", &START[..40])).unwrap();
        let mut log = Log::new(&folder);
        log.follow();
        assert!(!log.current.running);
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(format!("{}\r\n", &START[40..]).as_bytes())
            .unwrap();
        log.follow();
        assert!(log.current.running);
        log.check_for_new_file();
        log.follow();
        assert!(log.current.running && log.current.number == 1);

        // The client can move its log away while it is being read.
        drop(file);
        fs::rename(&path, folder.join("TFT-backup.log")).unwrap();
        fs::write(&path, "Log file open, two\r\n").unwrap();
        log.check_for_new_file();
        log.follow();
        assert!(!log.current.running);
        fs::remove_dir_all(&folder).unwrap();
    }
}
