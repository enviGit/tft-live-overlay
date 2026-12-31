//! Comps from TFTAcademy and icons from Riot's Data Dragon. Everything runs on
//! a background thread, once: what was downloaded stays on disk. Nothing about
//! the player or the game is sent.

use std::{
    collections::HashMap,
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
    guide::{ACADEMY, Comp, academy, parse_comps, save_comps},
    names::Names,
    settings::beside,
};

const COMPS: &str = "https://tftacademy.com/api/tierlist/comps";
const ICONS: &str = "https://ddragon.leagueoflegends.com/cdn";
/// Comps change with a patch, not during an evening.
const MAX_AGE_SECS: u64 = 12 * 60 * 60;
/// Side of an icon in pixels, as it is kept.
pub const ICON: usize = 40;
const ICON_BYTES: usize = ICON * ICON * 4;

/// RGBA pixels of each icon by id.
pub type Icons = HashMap<String, Vec<u8>>;

pub enum News {
    Comps(Vec<Comp>),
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
        let path = folder().map(|folder| folder.join("kompozycje.json"));
        let text = path.as_ref().and_then(|path| fs::read(path).ok());
        let kept: Option<Value> = text.and_then(|text| serde_json::from_slice(&text).ok());
        let kept = kept.filter(|kept| kept["set"].as_u64() == Some(set));
        let kept = kept.unwrap_or_default();
        let age = now().saturating_sub(kept["fetched"].as_u64().unwrap_or(0));
        if age > MAX_AGE_SECS {
            let sender = self.sender.clone();
            spawn(move || {
                let Some(comps) = download_comps(set) else {
                    return;
                };
                if let Some(path) = path {
                    let comps = save_comps(&comps, &Names::embedded());
                    let data = json!({ "set": set, "fetched": now(), "comps": comps });
                    let _ = fs::write(path, data.to_string());
                }
                let _ = sender.send(News::Comps(comps));
            });
        }
        parse_comps(&kept["comps"], ACADEMY, &Names::embedded())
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

fn download_comps(set: u64) -> Option<Vec<Comp>> {
    let raw = get(&client().ok()?, COMPS).ok()?;
    let mut bytes = vec![0; raw.Length().ok()? as usize];
    DataReader::FromBuffer(&raw)
        .ok()?
        .ReadBytes(&mut bytes)
        .ok()?;
    let data = serde_json::from_slice(&bytes).ok()?;
    let comps = academy(&data, set, &Names::embedded());
    (!comps.is_empty()).then_some(comps)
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
