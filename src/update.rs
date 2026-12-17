//! Inspect stable releases from the official repository. No account credentials are sent.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

const ASSET: &str = "leetdesk-windows-x86_64.zip";
const EXE: &str = "leetdesk.exe";
const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Update {
    pub tag: String,
    digest: String,
    size: u64,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
    state: String,
}

fn version(value: &str) -> Option<[u32; 3]> {
    let parts: Vec<_> = value.split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    let mut result = [0; 3];
    for (slot, part) in result.iter_mut().zip(parts) {
        if !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    Some(result)
}

fn select(json: &[u8], current: &str) -> Result<Option<Update>> {
    let release: Release = serde_json::from_slice(json)?;
    let current = version(current).context("unsupported installed version")?;
    let available = release
        .tag_name
        .strip_prefix('v')
        .and_then(version)
        .context("unsupported release tag")?;
    if release.draft || release.prerelease || available <= current {
        return Ok(None);
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == ASSET && a.state == "uploaded")
        .context("the release does not have a Windows x64 ZIP")?;
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("the Windows ZIP does not have a valid SHA-256 digest")?;
    ensure!(
        (1..=MAX_BYTES).contains(&asset.size),
        "unexpected download size"
    );
    Ok(Some(Update {
        tag: release.tag_name,
        digest: digest.to_ascii_lowercase(),
        size: asset.size,
    }))
}

fn verify_archive(update: &Update, bytes: &[u8]) -> Result<()> {
    use sha2::{Digest, Sha256};
    ensure!(
        bytes.len() as u64 == update.size,
        "incomplete Windows download"
    );
    ensure!(
        format!("{:x}", Sha256::digest(bytes)) == update.digest,
        "Windows download checksum mismatch"
    );
    Ok(())
}

fn extract_exe(bytes: &[u8], output: &mut impl std::io::Write) -> Result<()> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let entry = zip.by_name(EXE)?;
    ensure!(
        !entry.is_dir() && (2..=MAX_BYTES).contains(&entry.size()),
        "invalid executable in Windows ZIP"
    );
    let expected = entry.size();
    // Never extract other paths (README, nested files, or malicious paths).
    let written = std::io::copy(&mut entry.take(expected + 1), output)?;
    ensure!(written == expected, "incomplete executable in Windows ZIP");
    Ok(())
}

fn replace_and_restart(
    exe: &std::path::Path,
    stage: &std::path::Path,
    mut restart: impl FnMut() -> Result<()>,
    start_replacement: impl FnOnce() -> Result<()>,
) -> Result<()> {
    use std::fs;
    let backup = stage.join("previous.exe");
    if let Err(error) = fs::copy(exe, &backup) {
        let _ = restart();
        return Err(error.into());
    }
    // Stage is on the same volume. When the target is locked, leave it unchanged.
    if let Err(error) = fs::rename(stage.join("replacement.exe"), exe) {
        let _ = restart();
        return Err(error.into());
    }
    if let Err(error) = start_replacement() {
        fs::rename(&backup, exe)
            .context("rollback failed; previous.exe is still in the update folder")?;
        restart().context("previous executable was restored, but could not be started")?;
        return Err(error);
    }
    let _ = fs::remove_file(backup);
    Ok(())
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use super::*;
    use std::{
        ffi::{OsStr, OsString, c_void},
        fs,
        io::Read,
        path::{Path, PathBuf},
        process::Command,
        time::Duration,
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentPackageFullName(length: *mut u32, name: *mut u16) -> i32;
        fn GetCurrentPackageFamilyName(length: *mut u32, name: *mut u16) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut c_void,
            text: *const u16,
            caption: *const u16,
            flags: u32,
        ) -> i32;
    }

    pub fn is_setup() -> bool {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("leetdesk-setup.marker")))
            .is_some_and(|marker| marker.is_file())
    }

    pub fn is_portable() -> bool {
        // APPMODEL_ERROR_NO_PACKAGE. Fail closed for other unexpected results.
        !is_setup() && unsafe { GetCurrentPackageFullName(&mut 0, std::ptr::null_mut()) == 15700 }
    }

    pub fn packaged_data_dir() -> Result<Option<PathBuf>> {
        use std::os::windows::ffi::OsStringExt;
        let mut family = [0u16; 128];
        let mut length = family.len() as u32;
        let status = unsafe { GetCurrentPackageFamilyName(&mut length, family.as_mut_ptr()) };
        if status == 15700 {
            // APPMODEL_ERROR_NO_PACKAGE
            return Ok(None);
        }
        ensure!(
            status == 0 && (2..=128).contains(&length),
            "cannot read Windows package identity: {status}"
        );
        let family = OsString::from_wide(&family[..length as usize - 1]);
        let local =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is unavailable")?);
        ensure!(local.is_absolute(), "LOCALAPPDATA must be absolute");
        Ok(Some(local.join("Packages").join(family).join("LocalState")))
    }

    fn client() -> Result<reqwest::blocking::Client> {
        Ok(reqwest::blocking::Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(180))
            .user_agent(concat!("LeetDesk/", env!("CARGO_PKG_VERSION")))
            .build()?)
    }

    pub fn check() -> Result<Option<Update>> {
        ensure!(
            is_portable(),
            "this updater is only for portable ZIP installations"
        );
        let response = client()?
            .get("https://api.github.com/repos/WSPlXA/leetdesk/releases/latest")
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .send()?
            .error_for_status()?;
        let mut json = Vec::new();
        response.take(1024 * 1024).read_to_end(&mut json)?;
        select(&json, env!("CARGO_PKG_VERSION"))
    }

    pub struct Staged {
        dir: tempfile::TempDir,
    }

    pub fn stage(update: Update) -> Result<Staged> {
        ensure!(
            is_portable(),
            "this updater is only for portable ZIP installations"
        );
        let exe = std::env::current_exe()?;
        ensure!(
            exe.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.eq_ignore_ascii_case(EXE)),
            "the portable executable must be named leetdesk.exe"
        );
        let parent = exe
            .parent()
            .context("cannot locate the installation directory")?;
        // Refuse to self-update a folder the current user can't write to.
        let dir = tempfile::Builder::new()
            .prefix(".leetdesk-update-")
            .tempdir_in(parent)?;
        let url = format!(
            "https://github.com/WSPlXA/leetdesk/releases/download/{}/{ASSET}",
            update.tag
        );
        let response = client()?.get(url).send()?.error_for_status()?;
        let mut bytes = Vec::new();
        response.take(update.size + 1).read_to_end(&mut bytes)?;
        verify_archive(&update, &bytes)?;
        let replacement = dir.path().join("replacement.exe");
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&replacement)?;
        extract_exe(&bytes, &mut output)?;
        output.sync_all()?;
        drop(output);
        // Retain the Internet-origin marker rather than treating the download as a local file.
        let mut zone_stream = replacement.into_os_string();
        zone_stream.push(":Zone.Identifier");
        fs::write(zone_stream, "[ZoneTransfer]\r\nZoneId=3\r\n")
            .context("cannot preserve the download's Windows security zone; update manually")?;
        let helper = dir.path().join("updater.exe");
        fs::copy(&exe, helper)?;
        Ok(Staged { dir })
    }

    pub fn launch(staged: Staged, data_dir: &Path) -> Result<()> {
        let cwd = std::env::current_dir()?;
        let data_dir = cwd.join(data_dir);
        let exe = std::env::current_exe()?;
        Command::new(staged.dir.path().join("updater.exe"))
            .arg("--apply-portable-update")
            .arg(std::process::id().to_string())
            .arg(exe)
            .arg(data_dir)
            .arg("--")
            .args(std::env::args_os().skip(1))
            .current_dir(cwd)
            .spawn()?;
        let _ = staged.dir.keep();
        Ok(())
    }

    fn wait_for_parent(pid: u32) -> Result<()> {
        ensure!(
            pid > 0 && pid != std::process::id(),
            "invalid app process ID"
        );
        let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) }; // SYNCHRONIZE
        if handle.is_null() {
            let error = std::io::Error::last_os_error();
            // ERROR_INVALID_PARAMETER: the parent has already exited.
            ensure!(
                error.raw_os_error() == Some(87),
                "cannot wait for LeetDesk: {error}"
            );
        } else {
            let status = unsafe { WaitForSingleObject(handle, 45_000) };
            unsafe { CloseHandle(handle) };
            ensure!(
                status == 0,
                "LeetDesk did not close; original executable was not changed"
            );
        }
        Ok(())
    }

    fn restart(exe: &Path, data: &Path, args: &[OsString]) -> Result<std::process::Child> {
        // The frozen data directory takes precedence over any original relative argument.
        Ok(Command::new(exe)
            .arg("--data-dir")
            .arg(data)
            .args(args)
            .spawn()?)
    }

    pub fn apply(mut args: impl Iterator<Item = OsString>) -> Result<()> {
        let pid = args
            .next()
            .and_then(|a| a.into_string().ok())
            .context("missing PID")?
            .parse()?;
        let exe = PathBuf::from(args.next().context("missing app path")?);
        let data = PathBuf::from(args.next().context("missing data directory")?);
        ensure!(
            args.next().as_deref() == Some(OsStr::new("--")),
            "missing updater separator"
        );
        let mut rest = Vec::new();
        while let Some(arg) = args.next() {
            if arg == OsStr::new("--data-dir") {
                let _ = args.next();
            } else {
                rest.push(arg);
            }
        }
        let helper = std::env::current_exe()?;
        let dir = helper.parent().context("missing staging folder")?;
        let leaf = exe.file_name().and_then(OsStr::to_str);
        ensure!(
            leaf.is_some_and(|n| n.eq_ignore_ascii_case(EXE))
                && exe.parent() == dir.parent()
                && dir
                    .file_name()
                    .and_then(OsStr::to_str)
                    .is_some_and(|n| n.starts_with(".leetdesk-update-")),
            "the updater can only replace the adjacent portable executable"
        );
        let result = (|| {
            wait_for_parent(pid)?;
            replace_and_restart(
                &exe,
                dir,
                || restart(&exe, &data, &rest).map(|_| ()),
                || {
                    let mut child = restart(&exe, &data, &rest)?;
                    for _ in 0..12 {
                        std::thread::sleep(Duration::from_millis(250));
                        ensure!(
                            child.try_wait()?.is_none(),
                            "new version closed immediately; the previous executable was restored"
                        );
                    }
                    Ok(())
                },
            )
        })();
        if let Err(error) = &result {
            let _ = fs::write(dir.join("error.txt"), format!("{error:#}\n"));
            let text: Vec<u16> = format!("LeetDesk 未能完成更新 / Update failed.\n\n{error:#}")
                .encode_utf16()
                .chain([0])
                .collect();
            let caption: Vec<u16> = "LeetDesk".encode_utf16().chain([0]).collect();
            unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10) };
        }
        result
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
pub use windows::*;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn release(tag: &str, digest: Option<&str>) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "tag_name":tag, "draft":false, "prerelease":false,
            "assets":[{"name": ASSET,"digest":digest,"size":3,"state":"uploaded"}]
        }))
        .unwrap()
    }

    #[test]
    fn stable_upgrade_only_and_requires_a_digest() {
        let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(select(&release("v0.3.0", None), "0.3.0").unwrap().is_none());
        assert!(
            select(&release("v0.9.9", None), "0.10.0")
                .unwrap()
                .is_none()
        );
        assert!(select(&release("v0.10.0", None), "0.9.9").is_err());
        assert!(select(&release("v0.10.0/other", Some(digest)), "0.9.9").is_err());
        let update = select(&release("v0.10.0", Some(digest)), "0.9.9")
            .unwrap()
            .unwrap();
        assert_eq!(update.tag, "v0.10.0");
        assert!(verify_archive(&update, b"abc").is_ok());
        assert!(verify_archive(&update, b"abd").is_err());
        assert!(verify_archive(&update, b"ab").is_err());
    }

    #[test]
    fn extracts_only_the_expected_binary() {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("../data/notes.md", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"ignored").unwrap();
        zip.start_file(EXE, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"MZtest").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let mut extracted = Vec::new();
        extract_exe(&bytes, &mut extracted).unwrap();
        assert_eq!(extracted, b"MZtest");
    }
    #[test]
    fn failed_start_restores_the_binary_without_touching_data() {
        use std::fs;
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join(EXE);
        let notes = root.path().join("notes.md");
        let stage = root.path().join("stage");
        fs::create_dir(&stage).unwrap();
        fs::write(&app, b"old").unwrap();
        fs::write(&notes, b"my notes").unwrap();
        fs::write(stage.join("replacement.exe"), b"new").unwrap();
        let result = replace_and_restart(
            &app,
            &stage,
            || {
                assert_eq!(fs::read(&app).unwrap(), b"old");
                Ok(())
            },
            || {
                assert_eq!(fs::read(&app).unwrap(), b"new");
                anyhow::bail!("launch failed")
            },
        );
        assert!(result.is_err());
        assert_eq!(fs::read(&app).unwrap(), b"old");
        assert_eq!(fs::read(notes).unwrap(), b"my notes");
    }

    #[test]
    fn successful_start_keeps_replacement_without_touching_data() {
        use std::fs;
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join(EXE);
        let stage = root.path().join("stage");
        fs::create_dir(&stage).unwrap();
        fs::write(&app, b"old").unwrap();
        fs::write(stage.join("replacement.exe"), b"new").unwrap();
        replace_and_restart(&app, &stage, || panic!("unexpected rollback"), || Ok(())).unwrap();
        assert_eq!(fs::read(&app).unwrap(), b"new");
        assert!(!stage.join("previous.exe").exists());
    }
}
