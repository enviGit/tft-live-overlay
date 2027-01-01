//! Comps from BunnyMuffins and TFTAcademy, which also grades augments and items,
//! numbers from SeeMeta and tactics.tools, icons from Riot's Data Dragon,
//! the name of the newest patch from TFTips.
//! Everything runs on background threads, once: what was downloaded stays on
//! disk. New versions of the program come from GitHub. Nothing about the player
//! or the game is sent, except for `Web::guests`: it looks up the other players
//! by their names, and only when the player has switched that on.

use std::{
    collections::{BTreeMap, HashMap},
    fmt, fs,
    path::PathBuf,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use windows::{
    Foundation::Uri,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    },
    Storage::Streams::{DataReader, IBuffer, InMemoryRandomAccessStream},
    Web::Http::HttpClient,
    Win32::System::{
        Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL},
        WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    },
    core::HSTRING,
};

use crate::{
    augments, bunny,
    client::RiotId,
    duo::{self, Team},
    guide::{ACADEMY, Comp, OWN, academy, parse_comps, save_comps},
    names::Names,
    settings::beside,
    stats::{self, Kit, Profile},
    update::{self, Answer, Release, Update},
};

const COMPS: &str = "https://tftacademy.com/api/tierlist/comps";
const AUGMENTS: &str = "https://tftacademy.com/api/tierlist/augments";
const ITEMS: &str = "https://tftacademy.com/api/tierlist/items";
/// Files of an older shape are downloaded again.
const SHAPE: u64 = 7;
const BUNNY: &str = "https://bunnymuffins.lol/meta/";
const DUO: &str = "https://seemeta.com/en/tft/double-up";
const ICONS: &str = "https://ddragon.leagueoflegends.com/cdn";
/// Riot's list counts the patches of League of Legends. TFT has its own names.
const PATCHES: &str = "https://tftips.app/en/patches";
const VERSIONS: &str = "https://ddragon.leagueoflegends.com/api/versions.json";
/// Comps change with a patch, not during an evening.
const MAX_AGE_SECS: u64 = 12 * 60 * 60;
/// Numbers of single champions change slowly.
const WORN_AGE_SECS: u64 = 3 * 24 * 60 * 60;
/// Between two pages of the same site.
const PAUSE: Duration = Duration::from_millis(400);
/// The least time between two looks that the player asks for.
const AGAIN_SECS: u64 = 5;
/// Side of an icon in pixels, as it is kept.
pub const ICON: usize = 40;
const ICON_BYTES: usize = ICON * ICON * 4;

/// RGBA pixels of each icon by id.
pub type Icons = HashMap<String, Vec<u8>>;

pub type Scores = BTreeMap<String, f32>;
/// Letters by id.
pub type Tiers = BTreeMap<String, String>;

pub enum News {
    /// The source and all its comps.
    Comps(&'static str, Vec<Comp>),
    /// Scores by id.
    Augments(Scores),
    Items(Tiers),
    /// How comps do in Double Up.
    Teams(Vec<Team>),
    /// How champions do with special items, by the champion's id.
    Worn(Vec<(String, Kit)>),
    /// Another player of the match. None when the site does not know them.
    Guest(RiotId, Option<Profile>),
    /// Those that are there, and those that no answer came for.
    Icons(Icons, Vec<(&'static str, String)>),
    Update(Update),
    /// How it goes with one of the lists, by its place in `LISTS`.
    List(usize, Look),
    /// The same for the question whether this is the newest version.
    Version(Look),
    /// A patch of TFT that is out, such as "19.2c".
    Patch(Patch),
    /// The newest data of Riot, such as "16.24".
    Data(String),
}

/// The set, the patch and the letter of a small one in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Patch(u32, u32, Option<char>);

impl Patch {
    /// The newest one on a page. Its name follows right after `before`.
    fn newest(page: &str, before: &str) -> Option<Self> {
        let places = page.match_indices(before);
        let rest = places.map(|(at, _)| &page[at + before.len()..]);
        rest.filter_map(Self::read).max()
    }

    /// The one that is out. The page also lists the next one, ahead of time.
    fn latest(page: &str) -> Option<Self> {
        let (before, _) = page.split_once(">Latest<")?;
        let (_, link) = before.rsplit_once("/patches/")?;
        Self::read(link)
    }

    fn read(text: &str) -> Option<Self> {
        let number = |text: &str| -> Option<(u32, usize)> {
            let digits = text.bytes().take_while(u8::is_ascii_digit).count();
            Some((text[..digits].parse().ok()?, digits))
        };
        let (set, end) = number(text)?;
        let rest = text[end..].strip_prefix('.')?;
        let (patch, end) = number(rest)?;
        let mut after = rest[end..].chars();
        let letter = after.next().filter(char::is_ascii_lowercase);
        let next = if letter.is_some() {
            after.next()
        } else {
            rest[end..].chars().next()
        };
        let is_whole = next.is_none_or(|next| !next.is_alphanumeric());
        is_whole.then_some(Self(set, patch, letter))
    }
}

impl fmt::Display for Patch {
    fn fmt(&self, to: &mut fmt::Formatter) -> fmt::Result {
        write!(to, "{}.{}", self.0, self.1)?;
        self.2.map_or(Ok(()), |letter| write!(to, "{letter}"))
    }
}

/// Files of the lists from TFTAcademy, of the comps from BunnyMuffins, and of
/// the numbers from SeeMeta.
pub const LISTS: [&str; 5] = [
    "comps.json",
    "augments.json",
    "items.json",
    "bunny.json",
    "duo.json",
];
/// The places of the last two. The program is still of use without them.
pub const BUNNY_LIST: usize = 3;
pub const DUO_LIST: usize = 4;
/// Numbers of the champions that were asked for.
const WORN: &str = "worn.json";

/// When something was asked for on the web.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Look {
    #[default]
    Never,
    Now,
    /// It worked, in seconds since 1970.
    Done(u64),
    Failed,
}

impl Look {
    /// Of several things at once: as good as the worst of them.
    pub fn of(all: &[Self]) -> Self {
        let done = all.iter().filter_map(|one| match one {
            Self::Done(at) => Some(*at),
            _ => None,
        });
        [Self::Now, Self::Failed, Self::Never]
            .into_iter()
            .find(|one| all.contains(one))
            .or_else(|| done.min().map(Self::Done))
            .unwrap_or_default()
    }

    /// Whether asking again makes sense. Nobody needs it every second.
    pub fn is_over(self) -> bool {
        match self {
            Self::Never | Self::Failed => true,
            Self::Now => false,
            Self::Done(at) => age(at) >= AGAIN_SECS,
        }
    }
}

pub struct Web {
    sender: Sender<News>,
    receiver: Receiver<News>,
}

fn folder() -> Option<PathBuf> {
    // Tests run at the same time and must not find what another one kept.
    if cfg!(test) {
        return None;
    }
    let folder = beside("tft-live-data")?;
    fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

/// Seconds since then. A time ahead of now comes from a clock that was wrong,
/// so it counts as old, too.
fn age(since: u64) -> u64 {
    now().abs_diff(since)
}

impl Web {
    pub fn new() -> Self {
        let (sender, receiver) = channel();
        Self { sender, receiver }
    }

    pub fn news(&self) -> Option<News> {
        self.receiver.try_recv().ok()
    }

    /// The comps of each source from the last download, and a new download when
    /// they are old or when it is `forced`.
    pub fn comps(&self, set: u64, forced: bool) -> [(&'static str, Vec<Comp>); 2] {
        let news = |source, comps: Vec<Comp>, names: &Names| {
            let data = save_comps(&comps, names);
            (!comps.is_empty()).then_some((data, News::Comps(source, comps)))
        };
        let theirs = self.list(0, set, COMPS, forced, move |answer| {
            let names = Names::embedded();
            news(ACADEMY, academy(&json_of(answer)?, set, &names), &names)
        });
        let sender = self.sender.clone();
        let own = self.list(BUNNY_LIST, set, BUNNY, forced, move |answer| {
            let names = Names::embedded();
            let page = String::from_utf8_lossy(answer);
            tell_patch(&sender, &page, "Patch ");
            news(OWN, bunny::comps(&page, set, &names), &names)
        });
        let names = Names::embedded();
        [(ACADEMY, theirs), (OWN, own)]
            .map(|(source, kept)| (source, parse_comps(&kept, source, &names)))
    }

    /// The same for the grades of augments.
    pub fn augments(&self, set: u64, forced: bool) -> Scores {
        let kept = self.list(1, set, AUGMENTS, forced, move |answer| {
            let scores = augments::academy(&json_of(answer)?, set);
            (!scores.is_empty()).then(|| (json!(scores), News::Augments(scores)))
        });
        let kept = kept.as_object().into_iter().flatten();
        kept.filter_map(|(id, score)| Some((id.clone(), score.as_f64()? as f32)))
            .collect()
    }

    /// The same for the grades of finished items: those that everybody can
    /// build, emblems, artifacts and radiant ones.
    pub fn items(&self, set: u64, forced: bool) -> Tiers {
        let kept = self.list(2, set, ITEMS, forced, move |answer| {
            let tiers = item_tiers(&json_of(answer)?, set);
            (!tiers.is_empty()).then(|| (json!(tiers), News::Items(tiers)))
        });
        let kept = kept.as_object().into_iter().flatten();
        kept.filter_map(|(id, tier)| Some((id.clone(), tier.as_str()?.to_owned())))
            .collect()
    }

    /// The same for how comps do in Double Up.
    pub fn teams(&self, set: u64, forced: bool) -> Vec<Team> {
        let kept = self.list(DUO_LIST, set, DUO, forced, move |answer| {
            let names = Names::embedded();
            let page = String::from_utf8_lossy(answer);
            let teams = duo::teams(&page, set, &names);
            let data = teams.iter().map(|team| team.save(&names)).collect();
            (!teams.is_empty()).then_some((data, News::Teams(teams)))
        });
        let kept = kept.as_array().into_iter().flatten();
        let names = Names::embedded();
        kept.filter_map(|team| Team::parse(team, &names)).collect()
    }

    /// How these champions do with special items, given by their ids. What is
    /// not kept yet or too old is looked up, one page after the other.
    pub fn worn(&self, set: u64, champions: Vec<String>) {
        /// Two comps in a row must not write the file at the same time.
        static ONE_BY_ONE: Mutex<()> = Mutex::new(());
        let path = folder().map(|folder| folder.join(WORN));
        let sender = self.sender.clone();
        spawn(move || {
            let _turn = ONE_BY_ONE.lock();
            let text = path.as_ref().and_then(|path| fs::read(path).ok());
            let kept = text.and_then(|text| json_of(&text));
            let fits = |kept: &Value| {
                kept["set"].as_u64() == Some(set) && kept["shape"].as_u64() == Some(SHAPE)
            };
            let kept = kept.filter(fits);
            let mut all = kept.map_or_else(|| json!({}), |mut kept| kept["champions"].take());
            let is_old = |id: &&String| {
                let fetched = all[id.as_str()]["fetched"].as_u64().unwrap_or(0);
                age(fetched) > WORN_AGE_SECS
            };
            let wanted: Vec<String> = champions.iter().filter(is_old).cloned().collect();
            let known = champions.into_iter().filter_map(|id| {
                let kit = stats::parse(&all[id.as_str()]["items"]);
                (!kit.is_empty()).then_some((id, kit))
            });
            let _ = sender.send(News::Worn(known.collect()));
            let mut new = Vec::new();
            for (at, id) in wanted.into_iter().enumerate() {
                if at > 0 {
                    thread::sleep(PAUSE);
                }
                let page = download(&stats::champion_page(&id));
                let page = page.map(|page| String::from_utf8_lossy(&page).into_owned());
                if let Some(kit) = page.and_then(|page| stats::worn(&page, &id)) {
                    // Right after a patch there may be no numbers yet.
                    if kit.is_empty() && !stats::parse(&all[id.as_str()]["items"]).is_empty() {
                        continue;
                    }
                    all[id.as_str()] = json!({ "fetched": now(), "items": stats::save(&kit) });
                    new.push((id, kit));
                }
            }
            if !new.is_empty() {
                let data = json!({ "shape": SHAPE, "set": set, "champions": all });
                if let Some(path) = path {
                    let _ = fs::write(path, data.to_string());
                }
                let _ = sender.send(News::Worn(new));
            }
        });
    }

    /// Looks up players by their names, one after the other. Nothing of it is
    /// written to the disk.
    pub fn guests(&self, region: &'static str, guests: Vec<RiotId>) {
        let sender = self.sender.clone();
        spawn(move || {
            let names = Names::embedded();
            // Tests must not ask anybody for names that they made up.
            let folder = std::env::var_os("TFT_LIVE_PROFILES").map(PathBuf::from);
            for (at, who) in guests.into_iter().enumerate() {
                let page = match &folder {
                    Some(folder) => fs::read(folder.join(format!("{}.html", who.name))).ok(),
                    None => {
                        if at > 0 {
                            thread::sleep(PAUSE);
                        }
                        download(&stats::player_page(region, &who))
                    }
                };
                let page = page.map(|page| String::from_utf8_lossy(&page).into_owned());
                let profile = page.and_then(|page| Profile::read(&page, &names));
                if sender.send(News::Guest(who, profile)).is_err() {
                    return;
                }
            }
        });
    }

    /// What was kept of a list. When it is too old, a new one is on its way:
    /// `understand` turns the answer into what to keep and what to tell.
    fn list(
        &self,
        which: usize,
        set: u64,
        url: &'static str,
        forced: bool,
        understand: impl FnOnce(&[u8]) -> Option<(Value, News)> + Send + 'static,
    ) -> Value {
        let path = folder().map(|folder| folder.join(LISTS[which]));
        let text = path.as_ref().and_then(|path| fs::read(path).ok());
        let kept: Option<Value> = text.and_then(|text| serde_json::from_slice(&text).ok());
        let fits = |kept: &Value| {
            kept["set"].as_u64() == Some(set) && kept["shape"].as_u64() == Some(SHAPE)
        };
        let mut kept = kept.filter(fits).unwrap_or_default();
        let fetched = kept["fetched"].as_u64().unwrap_or(0);
        if !forced && age(fetched) <= MAX_AGE_SECS {
            let _ = self.sender.send(News::List(which, Look::Done(fetched)));
        } else {
            let sender = self.sender.clone();
            let _ = sender.send(News::List(which, Look::Now));
            spawn(move || {
                let answer = if forced {
                    download(&fresh(url))
                } else {
                    download(url)
                };
                let Some((list, news)) = answer.and_then(|answer| understand(&answer)) else {
                    let _ = sender.send(News::List(which, Look::Failed));
                    return;
                };
                if let Some(path) = path {
                    let data =
                        json!({ "shape": SHAPE, "set": set, "fetched": now(), "list": list });
                    let _ = fs::write(path, data.to_string());
                }
                let _ = sender.send(news);
                let _ = sender.send(News::List(which, Look::Done(now())));
            });
        }
        kept["list"].take()
    }

    /// Looks for a newer version, and puts it in place when that is wanted.
    pub fn update(&self, install: bool) {
        let sender = self.sender.clone();
        let _ = sender.send(News::Version(Look::Now));
        spawn(move || {
            let news = match update::check() {
                Answer::Newer(release) if install || release.is_by_hand() => {
                    News::Update(update::install(release))
                }
                Answer::Newer(release) => News::Update(Update::Found(release)),
                Answer::Newest => News::Version(Look::Done(now())),
                Answer::None => News::Version(Look::Failed),
            };
            let _ = sender.send(news);
        });
    }

    /// Asks which patch the game has, and whether Riot has newer data than the
    /// program.
    pub fn patch(&self) {
        let sender = self.sender.clone();
        spawn(move || {
            let page = download(&fresh(PATCHES)).unwrap_or_default();
            if let Some(patch) = Patch::latest(&String::from_utf8_lossy(&page)) {
                let _ = sender.send(News::Patch(patch));
            }
            let versions = download_json(&fresh(VERSIONS));
            let newest = versions.as_ref().and_then(|all| all[0].as_str());
            if let Some(newest) = newest {
                let _ = sender.send(News::Data(patch_of(newest)));
            }
        });
    }

    pub fn install(&self, release: Release) {
        let sender = self.sender.clone();
        spawn(move || {
            let _ = sender.send(News::Update(update::install(release)));
        });
    }

    /// Sends the icons from disk, and those that had to be downloaded.
    /// `wanted` are pairs of kind and id.
    pub fn icons(&self, version: &str, wanted: Vec<(&'static str, String)>) {
        let (sender, version) = (self.sender.clone(), version.to_owned());
        spawn(move || {
            let folder = folder().map(|folder| folder.join(&version));
            if let Some(folder) = &folder {
                let _ = fs::create_dir_all(folder);
            }
            let mut http = None;
            let (mut is_online, mut last) = (true, None);
            let (mut icons, mut missing) = (Icons::new(), Vec::new());
            for (kind, id) in wanted {
                // Ids are made of letters, digits, _ and +.
                let path = folder
                    .as_ref()
                    .map(|folder| folder.join(format!("{id}.rgba")));
                let kept = path.as_ref().and_then(|path| fs::read(path).ok());
                let kept = kept.filter(|pixels| pixels.len() == ICON_BYTES);
                if let Some(pixels) = kept {
                    icons.insert(id, pixels);
                    continue;
                }
                if http.is_none() {
                    http = client().ok();
                }
                let Some(http) = http.as_ref().filter(|_| is_online) else {
                    missing.push((kind, id));
                    continue;
                };
                // A plus would be read as a space.
                let name = id.replace('+', "%2B");
                let url = format!("{ICONS}/{version}/img/{kind}/{name}.png");
                match get(http, &url) {
                    Ok(picture) => {
                        let Ok(pixels) = decode(&picture) else {
                            continue;
                        };
                        if let Some(path) = &path {
                            let _ = fs::write(path, &pixels);
                        }
                        icons.insert(id, pixels);
                    }
                    Err(error) if is_answer(&error) => {}
                    // Without a network there is no need to try the others.
                    Err(_) => {
                        is_online = false;
                        last = Some((kind, id));
                    }
                }
            }
            // The others go first the next time.
            missing.extend(last);
            let _ = sender.send(News::Icons(icons, missing));
        });
    }
}

fn tell_patch(sender: &Sender<News>, page: &str, before: &str) {
    if let Some(patch) = Patch::newest(page, before) {
        let _ = sender.send(News::Patch(patch));
    }
}

/// The newest list of each kind of item for a set.
fn item_tiers(answer: &Value, set: u64) -> Tiers {
    let lists = answer["items_tierlists"].as_array().into_iter().flatten();
    let mut newest: BTreeMap<&str, &Value> = BTreeMap::new();
    for list in lists.filter(|list| list["set"] == set) {
        let Some(kind) = list["type"].as_str() else {
            continue;
        };
        let known = newest.entry(kind).or_insert(list);
        if known["updated"].as_str() < list["updated"].as_str() {
            *known = list;
        }
    }
    let tiers = newest.values().filter_map(|list| list["tier"].as_object());
    let ids = tiers.flatten().flat_map(|(tier, ids)| {
        let ids = ids.as_array().into_iter().flatten();
        ids.filter_map(|id| Some((id.as_str()?.to_owned(), tier.clone())))
    });
    ids.collect()
}

/// A background thread that may use WinRT and yields to the game.
fn spawn(work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new().spawn(move || {
        // SAFETY: affects only this thread, which owns no COM objects yet.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
        work();
    });
}

/// "16.24" for the version "16.24.1".
pub fn patch_of(version: &str) -> String {
    let parts: Vec<&str> = version.split('.').take(2).collect();
    parts.join(".")
}

/// An address that is new each time, so that Windows does not answer from its
/// cache.
pub fn fresh(url: &str) -> String {
    format!("{url}?t={}", now())
}

pub fn download_json(url: &str) -> Option<Value> {
    json_of(&download(url)?)
}

fn download(url: &str) -> Option<Vec<u8>> {
    let raw = get(&client().ok()?, url).ok()?;
    bytes_of(&raw).ok()
}

fn json_of(raw: &[u8]) -> Option<Value> {
    serde_json::from_slice(raw).ok()
}

pub fn bytes_of(raw: &IBuffer) -> windows::core::Result<Vec<u8>> {
    let mut bytes = vec![0; raw.Length()? as usize];
    DataReader::FromBuffer(raw)?.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

/// The HTTP client built into Windows, so no TLS library is shipped.
pub fn client() -> windows::core::Result<HttpClient> {
    let client = HttpClient::new()?;
    client
        .DefaultRequestHeaders()?
        .TryAppendWithoutValidation(&HSTRING::from("User-Agent"), &HSTRING::from("overlay/1"))?;
    Ok(client)
}

pub fn get(client: &HttpClient, url: &str) -> windows::core::Result<IBuffer> {
    client
        .GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?
        .join()
}

/// Whether the server did answer, but has no such file. Windows turns the status
/// into an error with this beginning.
fn is_answer(error: &windows::core::Error) -> bool {
    error.code().0.cast_unsigned() >> 16 == 0x8019
}

fn decode(picture: &IBuffer) -> windows::core::Result<Vec<u8>> {
    let stream = InMemoryRandomAccessStream::new()?;
    stream.WriteAsync(picture)?.join()?;
    stream.Seek(0)?;
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(ICON as u32)?;
    transform.SetScaledHeight(ICON as u32)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = BitmapDecoder::CreateAsync(&stream)?
        .join()?
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Rgba8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    Ok(pixels.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_looks_are_as_good_as_the_worst() {
        let (now, done) = (Look::Now, Look::Done);
        assert_eq!(Look::of(&[done(5), done(3)]), done(3));
        assert_eq!(Look::of(&[done(5), Look::Failed]), Look::Failed);
        assert_eq!(Look::of(&[Look::Failed, now, done(1)]), now);
        assert_eq!(Look::of(&[]), Look::Never);
        assert!(!now.is_over() && done(1).is_over() && Look::Failed.is_over());
        assert!(!done(super::now()).is_over());
        assert_eq!(patch_of("16.24.1"), "16.24");
        let list = r#"<a href="/patches/19.2c">Patch 19.2c</a><a href="/patches/19.2b">
            <a href="/patches/19.2"> <a href="/patches/19.10x1"> <a href="/patches/all">"#;
        let newest = |page: &str, before| {
            let patch = Patch::newest(page, before);
            patch.map(|patch| patch.to_string())
        };
        assert_eq!(newest(list, "/patches/").as_deref(), Some("19.2c"));
        let page = r#"<h2>Upcoming Patches</h2><a href="/patches/19.3">Patch 19.3</a><a
            href="/patches/19.2c">Patch 19.2c <b>Latest</b></a><a href="/patches/19.2">"#;
        let latest = Patch::latest(page).map(|patch| patch.to_string());
        assert_eq!(latest.as_deref(), Some("19.2c"));
        assert_eq!(Patch::latest(list), None);
        let title = "Meta Snapshot Patch 19.2b - Patch notes";
        assert_eq!(newest(title, "Patch ").as_deref(), Some("19.2b"));
        assert_eq!(newest("Patch 19.10", "Patch ").as_deref(), Some("19.10"));
        assert_eq!(newest("Patch of today", "Patch "), None);
        let [old, small, new] = ["19.2", "19.2a", "19.10"].map(Patch::read);
        assert!(old < small && small < new);
    }

    #[test]
    fn the_newest_list_of_each_kind_counts() {
        let answer = json!({ "items_tierlists": [
            { "set": 19, "type": "emblems", "updated": "2026-12-01", "tier": { "S": ["DA_Jazz19_Emblem"] } },
            { "set": 19, "type": "emblems", "updated": "2026-12-30", "tier": {
                "S": ["DA_KDA19_Emblem"], "C": ["DA_Jazz19_Emblem"]
            } },
            { "set": 19, "type": "ornns", "updated": "2026-12-31", "tier": { "S": ["DA_Artifact"] } },
            { "set": 18, "type": "emblems", "updated": "2026-12-31", "tier": { "S": ["Old"] } }
        ] });
        let tiers = item_tiers(&answer, 19);
        assert_eq!(
            (&*tiers["DA_KDA19_Emblem"], &*tiers["DA_Jazz19_Emblem"]),
            ("S", "C")
        );
        assert_eq!(tiers["DA_Artifact"], "S");
        assert_eq!(tiers.len(), 3);
        assert!(item_tiers(&json!({}), 19).is_empty());
    }
}
