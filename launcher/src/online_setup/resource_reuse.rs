//! Copy compatible prepared data into a fresh owned cache, never donor saves/accounts.
use crate::i18n::tr;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

fn ordinary(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    metadata.is_file() || metadata.is_dir()
}

fn copy_tree(source: &Path, target: &Path, depth: usize) -> Result<usize, String> {
    let failed = || {
        tr("Existing resource files could not be reused safely. Choose another game folder or retry setup.").to_string()
    };
    if depth > 24 || !ordinary(&fs::symlink_metadata(source).map_err(|_| failed())?) {
        return Err(failed());
    }
    let mut count = 0;
    for entry in fs::read_dir(source).map_err(|_| failed())? {
        let entry = entry.map_err(|_| failed())?;
        let name = entry.file_name();
        let text = name.to_string_lossy().to_ascii_lowercase();
        if matches!(
            text.as_str(),
            "horizon-data.bin" | ".horizon-prepare.lock" | ".last-used"
        ) || text.ends_with(".log")
        {
            continue;
        }
        if matches!(
            text.as_str(),
            "accounts.json"
                | "secrets.json"
                | ".secrets"
                | "saves"
                | "worlds"
                | "account-session.lock"
        ) {
            return Err(failed());
        }
        let metadata = fs::symlink_metadata(entry.path()).map_err(|_| failed())?;
        if !ordinary(&metadata) {
            return Err(failed());
        }
        let destination = target.join(name);
        if metadata.is_dir() {
            fs::create_dir(&destination).map_err(|_| failed())?;
            count += copy_tree(&entry.path(), &destination, depth + 1)?;
        } else {
            let mut input = File::open(entry.path()).map_err(|_| failed())?;
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&destination)
                .map_err(|_| failed())?;
            let mut expected = Sha256::new();
            let mut block = [0; 65536];
            loop {
                let length = input.read(&mut block).map_err(|_| failed())?;
                if length == 0 {
                    break;
                }
                expected.update(&block[..length]);
                output.write_all(&block[..length]).map_err(|_| failed())?;
            }
            output.flush().map_err(|_| failed())?;
            drop(output);
            let mut copied = File::open(&destination).map_err(|_| failed())?;
            let mut actual = Sha256::new();
            loop {
                let length = copied.read(&mut block).map_err(|_| failed())?;
                if length == 0 {
                    break;
                }
                actual.update(&block[..length]);
            }
            if expected.finalize() != actual.finalize() {
                return Err(failed());
            }
            count += 1;
        }
    }
    Ok(count)
}

pub(super) fn reuse(source: &Path, imported_root: &Path) -> Result<bool, String> {
    let unavailable = || tr("The resource cache folder is unavailable.").to_string();
    let imported_root =
        crate::backend::plain(imported_root.canonicalize().map_err(|_| unavailable())?);
    if !super::cache_reuse::ordinary(&imported_root) || !imported_root.is_dir() {
        return Err(unavailable());
    }
    let version = horizon_platform::version::VANILLA_VERSION;
    let target = imported_root.join(".local/horizon-client").join(version);
    // Never let a linked cache become a repair target outside this owned import.
    if !super::cache_reuse::ordinary(&target) {
        return Err(unavailable());
    }
    let mut cache = imported_root.clone();
    for part in [".local", "horizon-client", version] {
        cache.push(part);
        match fs::symlink_metadata(&cache) {
            Ok(metadata) if metadata.is_dir() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => return Err(unavailable()),
        }
    }
    if crate::online_files::prepared_valid(&target) {
        return Ok(true);
    }
    // Preserve interrupted/modified caches; the normal provider repairs its own cache.
    if target.exists() || !crate::online_files::prepared_valid(source) {
        return Ok(false);
    }
    let parent = target
        .parent()
        .ok_or_else(|| tr("The resource cache folder is unavailable.").to_string())?;
    fs::create_dir_all(parent)
        .map_err(|_| tr("The resource cache folder is unavailable.").to_string())?;
    let stage = tempfile::Builder::new()
        .prefix(".ugn-reuse-")
        .tempdir_in(parent)
        .map_err(|_| tr("The resource cache folder is unavailable.").to_string())?;
    copy_tree(source, stage.path(), 0)?;
    if !crate::online_files::prepared_valid(stage.path()) {
        return Err(tr(
            "Detected resource files changed during setup. Detect game files again and retry.",
        )
        .into());
    }
    fs::rename(stage.path(), &target).map_err(|_| {
        tr("Detected resources could not be installed. Close the game and retry setup.").to_string()
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn copying_resources_preserves_the_donor_and_excludes_private_and_root_bound_data() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        std::fs::create_dir_all(source.join("assets")).unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(source.join("assets/item.json"), b"original fixture asset").unwrap();
        std::fs::write(source.join("horizon-data.bin"), b"old root cache").unwrap();
        std::fs::write(source.join("export.log"), b"old process log").unwrap();
        assert_eq!(super::copy_tree(&source, &target, 0).unwrap(), 1);
        assert_eq!(
            std::fs::read(target.join("assets/item.json")).unwrap(),
            b"original fixture asset"
        );
        assert!(source.join("horizon-data.bin").is_file());
        assert!(!target.join("horizon-data.bin").exists());
        assert!(!target.join("export.log").exists());
        let private = tempfile::tempdir().unwrap();
        std::fs::write(private.path().join("accounts.json"), b"private fixture").unwrap();
        let unused = tempfile::tempdir().unwrap();
        assert!(super::copy_tree(private.path(), unused.path(), 0).is_err());
        assert_eq!(std::fs::read_dir(unused.path()).unwrap().count(), 0);
    }
}
