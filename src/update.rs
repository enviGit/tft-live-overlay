//! Keeps the program up to date: finds a newer release on GitHub, checks it
//! and puts it in place of this one. It is used from the next start on, so
//! nothing happens to a running match.

use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

use serde_json::Value;
use windows::{
    Security::Cryptography::Core::{HashAlgorithmNames, HashAlgorithmProvider},
    Storage::Streams::IBuffer,
};

use crate::{
    lang::{fill, tr},
    web::{bytes_of, client, download_json, fresh, get},
};

const LATEST: &str = "https://api.github.com/repos/enviGit/tft-live-overlay/releases/latest";
const PAGES: &str = "https://github.com/";
const ARCHIVE: &str = "TFT-Live.zip";
/// Name of the program inside the archive.
const PROGRAM: &str = "TFT Live.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The program to start again once this one has closed.
static RESTART: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// The page for people.
    page: String,
    /// None when this version does not know any file of the release. Then the
    /// player gets the page.
    archive: Option<Archive>,
}

#[derive(Clone, Debug, PartialEq)]
struct Archive {
    address: String,
    /// Lowercase hex.
    sha256: String,
}

impl Release {
    /// Only the player can get it.
    pub fn is_by_hand(&self) -> bool {
        self.archive.is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// There is a newer release.
    Found(Release),
    Loading(Release),
    /// It is in place and only has to be started.
    Ready(Release),
    /// It could not be put in place.
    Failed(Release),
}

impl Update {
    pub fn release(&self) -> &Release {
        let (Self::Found(one) | Self::Loading(one) | Self::Ready(one) | Self::Failed(one)) = self;
        one
    }
}

/// This version, or another one that a test gives.
fn current() -> String {
    std::env::var("TFT_LIVE_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").into())
}

/// What GitHub says about this version.
pub enum Answer {
    Newer(Release),
    Newest,
    None,
}

/// Asks for the newest release. Belongs on a background thread, like everything
/// here that downloads.
pub fn check() -> Answer {
    // The program that this one replaced can be deleted by now.
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(exe.with_extension("old"));
    }
    match download_json(&fresh(LATEST)).and_then(|answer| read_release(&answer)) {
        Some(release) if is_newer(&release.version, &current()) => Answer::Newer(release),
        Some(_) => Answer::Newest,
        None => Answer::None,
    }
}

fn read_release(answer: &Value) -> Option<Release> {
    let mut assets = answer["assets"].as_array()?.iter();
    let asset = assets.find(|asset| asset["name"] == ARCHIVE);
    // Without a checksum it is as good as missing.
    let archive = asset.and_then(|asset| {
        let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        Some(Archive {
            address: asset["browser_download_url"].as_str()?.into(),
            sha256: sha256.to_lowercase(),
        })
    });
    Some(Release {
        version: answer["tag_name"].as_str()?.trim_start_matches('v').into(),
        page: answer["html_url"].as_str()?.into(),
        archive,
    })
}

fn is_newer(found: &str, current: &str) -> bool {
    let parts = |version: &str| -> Option<Vec<u32>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    match (parts(found), parts(current)) {
        (Some(found), Some(current)) => found > current,
        _ => false,
    }
}

/// Downloads the release and puts it in place.
pub fn install(release: Release) -> Update {
    match put_in_place(&release) {
        Some(()) => Update::Ready(release),
        None => Update::Failed(release),
    }
}

fn put_in_place(release: &Release) -> Option<()> {
    let archive = release.archive.as_ref()?;
    let exe = std::env::current_exe().ok()?;
    // Next to the program, which also shows whether the folder can be written.
    let work = exe.with_file_name("tft-live-update");
    fs::create_dir_all(&work).ok()?;
    let done = download(archive, &work).and_then(|()| replace(&exe, &work.join(PROGRAM)));
    let _ = fs::remove_dir_all(&work);
    done
}

fn download(archive: &Archive, work: &Path) -> Option<()> {
    let data = get(&client().ok()?, &archive.address).ok()?;
    if sha256(&data).ok()? != archive.sha256 {
        return None;
    }
    let zip = work.join("update.zip");
    fs::write(&zip, bytes_of(&data).ok()?).ok()?;
    // Part of Windows since 10 version 1803, so nothing is shipped to unpack.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let status = Command::new(Path::new(&system).join("System32").join("tar.exe"))
        // It reads names with other letters than English ones in its own way, so
        // it gets no path at all.
        .args(["-xf", "update.zip"])
        .current_dir(work)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    (status.ok()?.success() && work.join(PROGRAM).is_file()).then_some(())
}

/// A running program cannot be overwritten, but it can be renamed.
fn replace(exe: &Path, new: &Path) -> Option<()> {
    let old = exe.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).ok()?;
    // A renamed file is there as a whole or not at all.
    let done = fs::rename(new, exe).or_else(|_| fs::copy(new, exe).map(drop));
    if done.is_err() {
        // Back to the version that works.
        let _ = fs::remove_file(exe);
        let _ = fs::rename(&old, exe);
        return None;
    }
    Some(())
}

/// The new program starts as soon as this one has closed.
pub fn plan_restart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = RESTART.set(exe);
    }
}

/// Called at the very end, when the key is free for the new program.
pub fn restart() {
    if let Some(exe) = RESTART.get() {
        let _ = Command::new(exe).spawn();
    }
}

/// Shows the page of a release in the browser.
pub fn open_page(release: &Release) {
    if release.page.starts_with(PAGES) {
        let _ = Command::new("explorer.exe").arg(&release.page).spawn();
    }
}

/// What a row about it says: a title and what a click does.
pub fn words(update: &Update) -> (String, &'static str) {
    let version = &update.release().version;
    match update {
        Update::Found(_) => (
            fill("Version {version} is out", &[("version", &version)]),
            tr("Click to install it"),
        ),
        Update::Loading(_) => (
            fill("Version {version}", &[("version", &version)]),
            tr("On its way"),
        ),
        Update::Ready(_) => (
            fill("Version {version} is ready", &[("version", &version)]),
            tr("Click to restart, or just use it next time"),
        ),
        Update::Failed(_) => (
            fill("Version {version} is out", &[("version", &version)]),
            tr("It could not be installed. Click to download it"),
        ),
    }
}

fn sha256(data: &IBuffer) -> windows::core::Result<String> {
    let provider = HashAlgorithmProvider::OpenAlgorithm(&HashAlgorithmNames::Sha256()?)?;
    let hash = bytes_of(&provider.HashData(data)?)?;
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use windows::Storage::Streams::DataWriter;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.2.10", "0.2.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.2.4", "0.2.4"));
        assert!(!is_newer("0.2.3", "0.2.4"));
        assert!(!is_newer("0.3.0-beta", "0.2.4"));
    }

    #[test]
    fn a_release_without_its_archive_is_left_to_the_player() {
        let answer = |name: &str, digest: Value| {
            let answer = json!({ "tag_name": "v0.3.0", "html_url": "https://github.com/x", "assets": [
                { "name": "other.txt", "browser_download_url": "a", "digest": null },
                { "name": name, "browser_download_url": "b", "digest": digest },
            ] });
            read_release(&answer).unwrap()
        };
        let release = answer(ARCHIVE, json!("sha256:AB12"));
        assert_eq!(release.version, "0.3.0");
        let archive = release.archive.unwrap();
        assert_eq!((&*archive.address, &*archive.sha256), ("b", "ab12"));
        for release in [
            answer(ARCHIVE, json!(null)),
            answer(ARCHIVE, json!("md5:1")),
            answer("a-later-name.zip", json!("sha256:AB12")),
        ] {
            assert!(release.is_by_hand());
            // Nothing is touched, and the next click opens the page.
            assert_eq!(install(release.clone()), Update::Failed(release));
        }
        assert_eq!(read_release(&json!({ "message": "API rate limit" })), None);
    }

    #[test]
    fn hashes_like_everyone_else() {
        let writer = DataWriter::new().unwrap();
        writer.WriteBytes(b"abc").unwrap();
        assert_eq!(
            sha256(&writer.DetachBuffer().unwrap()).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_failed_replacement_keeps_the_old_program() {
        let folder = std::env::temp_dir().join(format!("tft-live-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (exe, new) = (folder.join("my overlay.exe"), folder.join("new"));
        fs::write(&exe, "old").unwrap();
        assert!(replace(&exe, &new).is_none());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "old");
        fs::write(&new, "new").unwrap();
        replace(&exe, &new).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        let old = exe.with_extension("old");
        assert_eq!(fs::read_to_string(old).unwrap(), "old");
        fs::remove_dir_all(folder).unwrap();
    }
}
