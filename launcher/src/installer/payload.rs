//! Explicit public-file inventory for complete per-user Windows installations.
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

const INVENTORY: &str = "UGN-Public-Payload.json";
const OWNED: &str = "UGN-Installed-Files.json";
const MAX_MANIFEST: u64 = 2 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    source_revision: String,
    files: BTreeMap<String, String>,
}

fn valid_name(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && !value.contains(['\\', ':', '\0'])
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        && path.to_string_lossy() == value
        && value.split('/').all(|part| {
            let lower = part.to_ascii_lowercase();
            !part.ends_with([' ', '.'])
                && !part.is_empty()
                && !matches!(
                    lower.as_str(),
                    "." | ".."
                        | ".local"
                        | ".git"
                        | "saves"
                        | "worlds"
                        | "accounts.json"
                        | "secrets.json"
                        | "account-session.lock"
                        | ".env"
                        | "ugn-online-provider.json"
                        | "ugn-online-provider.template.json"
                        | "ugn-installed-files.json"
                        | "ugn-public-payload.json"
                )
                && !matches!(
                    lower.split('.').next().unwrap_or(""),
                    "con"
                        | "prn"
                        | "aux"
                        | "nul"
                        | "com1"
                        | "com2"
                        | "com3"
                        | "com4"
                        | "com5"
                        | "com6"
                        | "com7"
                        | "com8"
                        | "com9"
                        | "lpt1"
                        | "lpt2"
                        | "lpt3"
                        | "lpt4"
                        | "lpt5"
                        | "lpt6"
                        | "lpt7"
                        | "lpt8"
                        | "lpt9"
                )
        })
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn digest(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|_| tr("A Windows installer payload file cannot be read.").to_string())?;
    let mut hash = Sha256::new();
    let mut bytes = [0; 65536];
    loop {
        let count = file
            .read(&mut bytes)
            .map_err(|_| tr("A Windows installer payload file cannot be read.").to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&bytes[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn read_manifest(path: &Path) -> Result<Manifest, String> {
    let file = File::open(path)
        .map_err(|_| tr("The complete Windows installer inventory is missing.").to_string())?;
    if file
        .metadata()
        .map_err(|_| tr("The Windows installer inventory cannot be read.").to_string())?
        .len()
        > MAX_MANIFEST
    {
        return Err(tr("The Windows installer inventory exceeds its permitted size.").into());
    }
    let manifest: Manifest = serde_json::from_reader(file.take(MAX_MANIFEST))
        .map_err(|_| tr("The Windows installer inventory is invalid.").to_string())?;
    let lower: BTreeSet<_> = manifest
        .files
        .keys()
        .map(|name| name.to_ascii_lowercase())
        .collect();
    if manifest.version != 1
        || !hex(&manifest.source_revision, 40)
        || manifest.files.is_empty()
        || manifest.files.len() > 8192
        || lower.len() != manifest.files.len()
        || manifest
            .files
            .iter()
            .any(|(name, checksum)| !valid_name(name) || !hex(checksum, 64))
    {
        return Err(tr("The Windows installer inventory contains unsafe or private files.").into());
    }
    Ok(manifest)
}

fn required(manifest: &Manifest) -> Result<(), String> {
    for name in [
        "horizon-launcher.exe",
        "UGN-Worlds.exe",
        "horizon-client.exe",
        "horizon-prepare.exe",
        "horizon-ctl.exe",
        "horizon-server.exe",
        "dxcompiler.dll",
        "DXC-LICENSE-MS.txt",
        "DXC-LICENSE-LLVM.txt",
        "DXC-NOTICE.txt",
        "research-lock.json",
        "SOURCE-REVISION.txt",
        "LICENSE",
        "THIRD_PARTY_NOTICES.md",
        "compatibility-provider/horizon-launcher.exe",
        "prerequisites/VC_redist.x64.exe",
    ] {
        if !manifest.files.contains_key(name) {
            return Err(tr("The Windows installer is incomplete. Download the complete verified setup program.").into());
        }
    }
    if manifest.files["UGN-Worlds.exe"] != manifest.files["horizon-client.exe"]
        || manifest.files["compatibility-provider/horizon-launcher.exe"]
            != crate::online_provider::PROVIDER_SHA256
    {
        return Err(tr(
            "The installer does not contain the approved UGN game and unchanged provider.",
        )
        .into());
    }
    Ok(())
}

fn regular_beneath(root: &Path, relative: &str, may_be_missing: bool) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_attributes() & 0x400 != 0 => {
                return Err(tr("Linked installer folders or files are refused.").into());
            }
            Ok(_) => {}
            Err(error) if may_be_missing && error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(tr("A required installer file or folder is unavailable.").into()),
        }
    }
    Ok(path)
}

/// True only for a complete SFX extraction, never for the old launcher-only setup.
pub(super) fn available() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .is_some_and(|root| root.join(INVENTORY).is_file() && root.join("payload").is_dir())
}

/// Validate all source bytes and destination ownership before changing any program.
pub(super) fn install(dir: &Path, progress: impl Fn(f32)) -> Result<(), String> {
    let own = std::env::current_exe()
        .map_err(|_| tr("The setup location cannot be resolved.").to_string())?;
    let beside = own
        .parent()
        .ok_or_else(|| tr("The setup folder is unavailable.").to_string())?;
    install_from(beside, dir, progress)
}

fn install_from(beside: &Path, dir: &Path, progress: impl Fn(f32)) -> Result<(), String> {
    let manifest = read_manifest(&beside.join(INVENTORY))?;
    required(&manifest)?;
    let source = beside.join("payload");
    if fs::symlink_metadata(&source)
        .map_err(|_| tr("The public installer payload is missing.").to_string())?
        .file_attributes()
        & 0x400
        != 0
    {
        return Err(tr("Linked installer folders or files are refused.").into());
    }
    let old = if dir.join(OWNED).is_file() {
        Some(read_manifest(&dir.join(OWNED))?)
    } else {
        None
    };
    for ancestor in dir.ancestors() {
        if fs::symlink_metadata(ancestor).is_ok_and(|meta| meta.file_attributes() & 0x400 != 0) {
            return Err(tr("Linked installer folders or files are refused.").into());
        }
    }
    for (name, checksum) in &manifest.files {
        let input = regular_beneath(&source, name, false)?;
        if !input.is_file() || digest(&input)? != checksum.to_ascii_lowercase() {
            return Err(tr(
                "A Windows installer payload checksum did not match. Download setup again.",
            )
            .into());
        }
        let output = regular_beneath(dir, name, true)?;
        if output.exists()
            && digest(&output)? != checksum.to_ascii_lowercase()
            && !old
                .as_ref()
                .and_then(|old| old.files.get(name))
                .is_some_and(|previous| {
                    digest(&output).is_ok_and(|actual| actual == previous.to_ascii_lowercase())
                })
        {
            return Err(tr("Setup preserved an existing file it does not own. Choose a fresh installation folder.").into());
        }
    }
    let revision = fs::read_to_string(source.join("SOURCE-REVISION.txt"))
        .map_err(|_| tr("The installer source revision cannot be read.").to_string())?;
    if revision.trim() != manifest.source_revision {
        return Err(tr("The installer source revision does not match its inventory.").into());
    }
    fs::create_dir_all(dir)
        .map_err(|_| tr("The installation folder cannot be created.").to_string())?;
    let stage = tempfile::tempdir_in(dir)
        .map_err(|_| tr("The installation staging folder cannot be created.").to_string())?;
    for (index, (name, checksum)) in manifest.files.iter().enumerate() {
        let output = stage.path().join(name);
        fs::create_dir_all(output.parent().unwrap())
            .map_err(|_| tr("The installation staging folder cannot be created.").to_string())?;
        fs::copy(source.join(name), &output)
            .map_err(|_| tr("A Windows runtime file could not be installed.").to_string())?;
        if digest(&output)? != checksum.to_ascii_lowercase() {
            return Err(
                tr("An installed Windows runtime file failed checksum verification.").into(),
            );
        }
        progress((index + 1) as f32 / manifest.files.len() as f32 * 0.8);
    }
    for (name, checksum) in &manifest.files {
        let output = dir.join(name);
        if output.is_file() && digest(&output)? == checksum.to_ascii_lowercase() {
            continue;
        }
        fs::create_dir_all(output.parent().unwrap())
            .map_err(|_| tr("The installation folder cannot be created.").to_string())?;
        super::place(&stage.path().join(name), &output).map_err(|_| tr("A Windows runtime file is in use or cannot be replaced. Close the game and retry setup.").to_string())?;
    }
    let mut pending = tempfile::NamedTempFile::new_in(dir)
        .map_err(|_| tr("The installed-file inventory cannot be written.").to_string())?;
    pending
        .write_all(&serde_json::to_vec_pretty(&manifest).unwrap())
        .map_err(|_| tr("The installed-file inventory cannot be written.").to_string())?;
    pending
        .persist(dir.join(OWNED))
        .map_err(|_| tr("The installed-file inventory cannot be saved.").to_string())?;
    progress(1.0);
    Ok(())
}

/// Remove only unchanged files in our owned inventory. Worlds and profile data are never listed.
pub(super) fn uninstall(dir: &Path, left: &mut Vec<String>) {
    let inventory = dir.join(OWNED);
    if !inventory.is_file() {
        return;
    }
    let Ok(manifest) = read_manifest(&inventory) else {
        left.push(
            tr("The installed-file inventory is invalid; runtime files were preserved.").into(),
        );
        return;
    };
    let mut folders = BTreeSet::new();
    for (name, expected) in manifest.files {
        let Ok(path) = regular_beneath(dir, &name, true) else {
            left.push(tr("A linked installed file was preserved.").into());
            continue;
        };
        if path.is_file() {
            if digest(&path).is_ok_and(|actual| actual == expected.to_ascii_lowercase()) {
                super::remove_file(&path, left);
            } else {
                left.push(format!(
                    "{} {}",
                    path.display(),
                    tr("was changed and has been preserved.")
                ));
            }
        }
        for parent in path.ancestors().skip(1).take_while(|path| *path != dir) {
            folders.insert(parent.to_path_buf());
        }
    }
    for folder in folders.iter().rev() {
        let _ = fs::remove_dir(folder);
    }
    super::remove_file(&inventory, left);
}

use std::os::windows::fs::MetadataExt;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corrupt_provider_cannot_partially_install_other_runtime_files() {
        let temp = tempfile::tempdir().unwrap();
        let beside = temp.path().join("setup");
        let payload = beside.join("payload");
        let installed = temp.path().join("installed");
        fs::create_dir_all(&payload).unwrap();
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("keep.txt"), b"user file").unwrap();
        let revision = "1234567890123456789012345678901234567890";
        let mut manifest = Manifest {
            version: 1,
            source_revision: revision.into(),
            files: BTreeMap::new(),
        };
        for name in [
            "horizon-launcher.exe",
            "UGN-Worlds.exe",
            "horizon-client.exe",
            "horizon-prepare.exe",
            "horizon-ctl.exe",
            "horizon-server.exe",
            "dxcompiler.dll",
            "DXC-LICENSE-MS.txt",
            "DXC-LICENSE-LLVM.txt",
            "DXC-NOTICE.txt",
            "research-lock.json",
            "SOURCE-REVISION.txt",
            "LICENSE",
            "THIRD_PARTY_NOTICES.md",
            "compatibility-provider/horizon-launcher.exe",
            "prerequisites/VC_redist.x64.exe",
        ] {
            let path = payload.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(
                &path,
                if name == "SOURCE-REVISION.txt" {
                    revision.as_bytes()
                } else {
                    b"test runtime"
                },
            )
            .unwrap();
            manifest.files.insert(name.into(), digest(&path).unwrap());
        }
        manifest.files.insert(
            "compatibility-provider/horizon-launcher.exe".into(),
            crate::online_provider::PROVIDER_SHA256.into(),
        );
        fs::write(
            beside.join(INVENTORY),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        assert!(install_from(&beside, &installed, |_| {}).is_err());
        assert_eq!(fs::read(installed.join("keep.txt")).unwrap(), b"user file");
        assert_eq!(fs::read_dir(&installed).unwrap().count(), 1);
    }

    #[test]
    fn uninstall_preserves_changed_runtime_and_unlisted_user_files() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        fs::create_dir(dir.join("docs")).unwrap();
        fs::create_dir(dir.join("saves")).unwrap();
        fs::write(dir.join("horizon-prepare.exe"), b"owned program").unwrap();
        fs::write(dir.join("docs/notice.txt"), b"original notice").unwrap();
        fs::write(dir.join("saves/user-world.txt"), b"user save").unwrap();
        let manifest = Manifest {
            version: 1,
            source_revision: "1234567890123456789012345678901234567890".into(),
            files: ["horizon-prepare.exe", "docs/notice.txt"]
                .into_iter()
                .map(|name| (name.into(), digest(&dir.join(name)).unwrap()))
                .collect(),
        };
        fs::write(dir.join(OWNED), serde_json::to_vec(&manifest).unwrap()).unwrap();
        fs::write(dir.join("docs/notice.txt"), b"user changed notice").unwrap();
        let mut left = Vec::new();
        uninstall(dir, &mut left);
        assert!(!dir.join("horizon-prepare.exe").exists());
        assert_eq!(
            fs::read(dir.join("docs/notice.txt")).unwrap(),
            b"user changed notice"
        );
        assert_eq!(
            fs::read(dir.join("saves/user-world.txt")).unwrap(),
            b"user save"
        );
        assert_eq!(left.len(), 1);
    }
}
