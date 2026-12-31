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
/// Names of the archive and of the program inside. Versions up to 0.3.0 only
/// know the second pair, so releases have both.
const ARCHIVES: [(&str, &str); 2] = [
    ("TFT-Live.zip", "TFT Live.exe"),
    ("tft-live-overlay-x64.zip", "tft-live-overlay.exe"),
];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The program to start again once this one has closed.
static RESTART: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// The page for people.
    page: String,
    archive: String,
    /// Name of the program in the archive.
    program: &'static str,
    /// Lowercase hex SHA-256 of the archive.
    sha256: String,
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

/// None when the release has no archive with a checksum.
fn read_release(answer: &Value) -> Option<Release> {
    let assets = answer["assets"].as_array()?;
    let (asset, program) = ARCHIVES.iter().find_map(|(archive, program)| {
        let asset = assets.iter().find(|asset| asset["name"] == *archive)?;
        Some((asset, *program))
    })?;
    let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?;
    Some(Release {
        version: answer["tag_name"].as_str()?.trim_start_matches('v').into(),
        page: answer["html_url"].as_str()?.into(),
        archive: asset["browser_download_url"].as_str()?.into(),
        program,
        sha256: sha256.to_lowercase(),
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
    let exe = std::env::current_exe().ok()?;
    // Next to the program, which also shows whether the folder can be written.
    let work = exe.with_file_name("tft-live-update");
    fs::create_dir_all(&work).ok()?;
    let done = download(release, &work).and_then(|()| replace(&exe, &work.join(release.program)));
    let _ = fs::remove_dir_all(&work);
    done
}

fn download(release: &Release, work: &Path) -> Option<()> {
    let archive = get(&client().ok()?, &release.archive).ok()?;
    if sha256(&archive).ok()? != release.sha256 {
        return None;
    }
    let zip = work.join("update.zip");
    fs::write(&zip, bytes_of(&archive).ok()?).ok()?;
    // Part of Windows since 10 version 1803, so nothing is shipped to unpack.
    let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let status = Command::new(Path::new(&system).join("System32").join("tar.exe"))
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(work)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    (status.ok()?.success() && work.join(release.program).is_file()).then_some(())
}

/// A running program cannot be overwritten, but it can be renamed.
fn replace(exe: &Path, new: &Path) -> Option<()> {
    let old = exe.with_extension("old");
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).ok()?;
    if fs::copy(new, exe).is_err() {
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
    fn a_release_needs_an_archive_with_a_checksum() {
        let answer = |digest: Value| {
            json!({ "tag_name": "v0.3.0", "html_url": "https://github.com/x", "assets": [
                { "name": "other.txt", "browser_download_url": "a", "digest": null },
                { "name": ARCHIVES[1].0, "browser_download_url": "b", "digest": digest },
            ] })
        };
        let release = read_release(&answer(json!("sha256:AB12"))).unwrap();
        assert_eq!((&*release.version, &*release.archive), ("0.3.0", "b"));
        assert_eq!(release.sha256, "ab12");
        assert_eq!(release.program, "tft-live-overlay.exe");
        // The new name goes first, wherever it stands.
        let mut both = answer(json!("sha256:AB12"));
        let new = json!({
            "name": "TFT-Live.zip", "browser_download_url": "c", "digest": "sha256:CD"
        });
        both["assets"].as_array_mut().unwrap().push(new);
        let release = read_release(&both).unwrap();
        assert_eq!((&*release.archive, release.program), ("c", "TFT Live.exe"));
        assert_eq!(read_release(&answer(json!(null))), None);
        assert_eq!(read_release(&answer(json!("md5:1"))), None);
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
