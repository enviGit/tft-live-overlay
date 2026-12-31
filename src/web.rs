//! Comps and grades of augments from TFTAcademy, icons from Riot's Data Dragon. Everything runs on
//! a background thread, once: what was downloaded stays on disk. Nothing about
//! the player or the game is sent.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::PathBuf,
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{SystemTime, UNIX_EPOCH},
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
    augments,
    guide::{ACADEMY, Comp, academy, parse_comps, save_comps},
    names::Names,
    settings::beside,
};

const COMPS: &str = "https://tftacademy.com/api/tierlist/comps";
const AUGMENTS: &str = "https://tftacademy.com/api/tierlist/augments";
/// Files of an older shape are downloaded again.
const SHAPE: u64 = 2;
const ICONS: &str = "https://ddragon.leagueoflegends.com/cdn";
/// Comps change with a patch, not during an evening.
const MAX_AGE_SECS: u64 = 12 * 60 * 60;
/// Side of an icon in pixels, as it is kept.
pub const ICON: usize = 40;
const ICON_BYTES: usize = ICON * ICON * 4;

/// RGBA pixels of each icon by id.
pub type Icons = HashMap<String, Vec<u8>>;

pub type Scores = BTreeMap<String, f32>;

pub enum News {
    Comps(Vec<Comp>),
    /// Scores by id.
    Augments(Scores),
    Icons(Icons),
}

pub struct Web {
    sender: Sender<News>,
    receiver: Receiver<News>,
}

fn folder() -> Option<PathBuf> {
    let folder = beside("tft-live-dane")?;
    fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

impl Web {
    pub fn new() -> Self {
        let (sender, receiver) = channel();
        Self { sender, receiver }
    }

    pub fn news(&self) -> Option<News> {
        self.receiver.try_recv().ok()
    }

    /// The comps from the last download, and a new download when they are old.
    pub fn comps(&self, set: u64) -> Vec<Comp> {
        let kept = self.list("kompozycje.json", set, COMPS, move |answer| {
            let names = Names::embedded();
            let comps = academy(answer, set, &names);
            let data = save_comps(&comps, &names);
            (!comps.is_empty()).then_some((data, News::Comps(comps)))
        });
        parse_comps(&kept, ACADEMY, &Names::embedded())
    }

    /// The same for the grades of augments.
    pub fn augments(&self, set: u64) -> Scores {
        let kept = self.list("augmenty.json", set, AUGMENTS, move |answer| {
            let scores = augments::academy(answer, set);
            (!scores.is_empty()).then(|| (json!(scores), News::Augments(scores)))
        });
        let kept = kept.as_object().into_iter().flatten();
        kept.filter_map(|(id, score)| Some((id.clone(), score.as_f64()? as f32)))
            .collect()
    }

    /// What was kept of a list. When it is too old, a new one is on its way:
    /// `understand` turns the answer into what to keep and what to tell.
    fn list(
        &self,
        file: &str,
        set: u64,
        url: &'static str,
        understand: impl FnOnce(&Value) -> Option<(Value, News)> + Send + 'static,
    ) -> Value {
        let path = folder().map(|folder| folder.join(file));
        let text = path.as_ref().and_then(|path| fs::read(path).ok());
        let kept: Option<Value> = text.and_then(|text| serde_json::from_slice(&text).ok());
        let fits = |kept: &Value| {
            kept["set"].as_u64() == Some(set) && kept["shape"].as_u64() == Some(SHAPE)
        };
        let mut kept = kept.filter(fits).unwrap_or_default();
        let age = now().saturating_sub(kept["fetched"].as_u64().unwrap_or(0));
        if age > MAX_AGE_SECS {
            let sender = self.sender.clone();
            spawn(move || {
                let answer = download(url);
                let Some((list, news)) = answer.and_then(|answer| understand(&answer)) else {
                    return;
                };
                if let Some(path) = path {
                    let data =
                        json!({ "shape": SHAPE, "set": set, "fetched": now(), "list": list });
                    let _ = fs::write(path, data.to_string());
                }
                let _ = sender.send(news);
            });
        }
        kept["list"].take()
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
            let mut icons = Icons::new();
            for (kind, id) in wanted {
                // Ids are made of letters, digits, _ and +.
                let path = folder
                    .as_ref()
                    .map(|folder| folder.join(format!("{id}.rgba")));
                let kept = path.as_ref().and_then(|path| fs::read(path).ok());
                let kept = kept.filter(|pixels| pixels.len() == ICON_BYTES);
                let pixels = kept.or_else(|| {
                    if http.is_none() {
                        http = client().ok();
                    }
                    // A plus would be read as a space.
                    let name = id.replace('+', "%2B");
                    let url = format!("{ICONS}/{version}/img/{kind}/{name}.png");
                    let pixels = get(http.as_ref()?, &url)
                        .and_then(|picture| decode(&picture))
                        .ok()?;
                    if let Some(path) = &path {
                        let _ = fs::write(path, &pixels);
                    }
                    Some(pixels)
                });
                icons.extend(pixels.map(|pixels| (id, pixels)));
            }
            let _ = sender.send(News::Icons(icons));
        });
    }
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

fn download(url: &str) -> Option<Value> {
    let raw = get(&client().ok()?, url).ok()?;
    let mut bytes = vec![0; raw.Length().ok()? as usize];
    DataReader::FromBuffer(&raw)
        .ok()?
        .ReadBytes(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The HTTP client built into Windows, so no TLS library is shipped.
fn client() -> windows::core::Result<HttpClient> {
    let client = HttpClient::new()?;
    client
        .DefaultRequestHeaders()?
        .TryAppendWithoutValidation(&HSTRING::from("User-Agent"), &HSTRING::from("overlay/1"))?;
    Ok(client)
}

fn get(client: &HttpClient, url: &str) -> windows::core::Result<IBuffer> {
    client
        .GetBufferAsync(&Uri::CreateUri(&HSTRING::from(url))?)?
        .join()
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
