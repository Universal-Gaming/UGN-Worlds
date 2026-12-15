//! Seed only hash-verified public game artifacts into the provider's private cache.
//! Account/ownership checks remain in the unchanged provider. Donors are read-only.
use crate::i18n::{tr, trf};
use crate::sources::{self, Pins};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_METADATA: u64 = 16 * 1024 * 1024;
const MAX_ARTIFACT: u64 = 512 * 1024 * 1024;
const MAX_OBJECTS: usize = 100_000;

fn cache_error() -> String {
    tr("The game-file cache cannot be created. Check folder permissions and try again.").into()
}

fn relative(value: &str) -> Option<PathBuf> {
    if value.is_empty() || value.len() > 240 || value.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut path = PathBuf::new();
    for part in value.split('/') {
        let lower = part.to_ascii_lowercase();
        let stem = lower.split('.').next()?;
        if part.is_empty()
            || matches!(part, "." | "..")
            || part.ends_with([' ', '.'])
            || matches!(stem, "con" | "prn" | "aux" | "nul")
            || (stem.len() == 4
                && (stem.starts_with("com") || stem.starts_with("lpt"))
                && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

pub(crate) fn ordinary(path: &Path) -> bool {
    path.ancestors()
        .all(|ancestor| match fs::symlink_metadata(ancestor) {
            Ok(meta) => {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return false;
                    }
                }
                !meta.file_type().is_symlink() && (meta.is_file() || meta.is_dir())
            }
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        })
}

fn sha1(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(crate) fn safe_source_lookup(root: &Path, version: &str) -> bool {
    // sources::find hashes candidate jars. Refuse redirects before that lookup,
    // including Prism's metadata-named jar and loader-specific version folders.
    for base in std::iter::once(root.to_path_buf()).chain(
        ["Install", "meta", "data", "datastore", "cache/minecraft"].map(|name| root.join(name)),
    ) {
        if !ordinary(&base) {
            return false;
        }
        for name in [
            format!("versions/{version}/{version}.jar"),
            format!("versions/{version}/{version}.json"),
            format!("configs/json/minecraft/{version}.json"),
            format!("libraries/com/mojang/minecraft/{version}/minecraft-{version}-client.jar"),
            format!("libraries/net/minecraft/client/{version}/client-{version}.jar"),
        ] {
            if !ordinary(&base.join(name)) {
                return false;
            }
        }
        let meta = base.join(format!("meta/net.minecraft/{version}.json"));
        if !ordinary(&meta) {
            return false;
        }
        if meta.is_file() {
            let Ok(file) = File::open(&meta) else {
                return false;
            };
            if !file.metadata().is_ok_and(|meta| meta.len() <= MAX_METADATA) {
                return false;
            }
            let mut bytes = Vec::new();
            if file.take(MAX_METADATA + 1).read_to_end(&mut bytes).is_err()
                || bytes.len() as u64 > MAX_METADATA
            {
                return false;
            }
            if let Ok(json) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(jar) = json["mainJar"]["name"]
                    .as_str()
                    .and_then(sources::maven_path)
                {
                    if !ordinary(&base.join("libraries").join(jar)) {
                        return false;
                    }
                }
            }
        }
        let versions = base.join("versions");
        if !ordinary(&versions) {
            return false;
        }
        if let Ok(entries) = fs::read_dir(versions) {
            for (index, entry) in entries.enumerate() {
                let Ok(entry) = entry else { return false };
                if index >= 4096 {
                    return false;
                }
                if let Some(name) = entry.file_name().to_str() {
                    if name.starts_with(&format!("{version}-"))
                        && !ordinary(&entry.path().join(format!("{name}.jar")))
                    {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Metadata-only preflight before a checker can open files below a donor tree.
/// It never follows linked children or enters account/world folders.
pub(crate) fn safe_tree(root: &Path) -> bool {
    if !ordinary(root) {
        return false;
    }
    if !root.exists() {
        return true;
    }
    let mut pending = vec![(root.to_path_buf(), 0)];
    let mut count = 0usize;
    while let Some((path, depth)) = pending.pop() {
        if depth > 24 {
            return false;
        }
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            return false;
        };
        if metadata.file_type().is_symlink() || (!metadata.is_file() && !metadata.is_dir()) {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        if !metadata.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&path) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else { return false };
            count += 1;
            if count > 100_000 {
                return false;
            }
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "accounts.json"
                    | "launcher_accounts.json"
                    | "secrets.json"
                    | ".secrets"
                    | ".secrets.json"
                    | ".env"
                    | "saves"
                    | "worlds"
                    | "account-session.lock"
            ) {
                return false;
            }
            pending.push((entry.path(), depth + 1));
        }
    }
    true
}

fn metadata(path: &Path, expected: &str) -> Option<Value> {
    if !sha1(expected) || !ordinary(path) {
        return None;
    }
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() || file.metadata().ok()?.len() > MAX_METADATA {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_METADATA + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_METADATA
        || format!("{:x}", Sha1::digest(&bytes)) != expected.to_ascii_lowercase()
    {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn copy_artifact(
    source: &Path,
    target: &Path,
    expected: &str,
    size: Option<u64>,
) -> Result<usize, String> {
    if !sha1(expected) || !ordinary(source) || !ordinary(target) || target.exists() {
        return Ok(0);
    }
    let Ok(mut source) = File::open(source) else {
        return Ok(0);
    };
    let Ok(meta) = source.metadata() else {
        return Ok(0);
    };
    if !meta.is_file() || meta.len() > MAX_ARTIFACT || size.is_some_and(|size| size != meta.len()) {
        return Ok(0);
    }
    let parent = target.parent().ok_or_else(cache_error)?;
    fs::create_dir_all(parent).map_err(|_| cache_error())?;
    if !ordinary(parent) {
        return Err(cache_error());
    }
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| cache_error())?;
    let mut hash = Sha1::new();
    let mut bytes = [0; 64 * 1024];
    let mut total = 0u64;
    loop {
        let count = source.read(&mut bytes).map_err(|_| cache_error())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_ARTIFACT {
            return Ok(0);
        }
        hash.update(&bytes[..count]);
        temporary
            .write_all(&bytes[..count])
            .map_err(|_| cache_error())?;
    }
    if format!("{:x}", hash.finalize()) != expected.to_ascii_lowercase()
        || size.is_some_and(|size| size != total)
    {
        return Ok(0);
    }
    match temporary.persist_noclobber(target) {
        Ok(_) => Ok(1),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(0),
        Err(_) => Err(cache_error()),
    }
}

/// Cache matching files only. A positive count is neither readiness nor ownership.
pub(super) fn seed(
    minecraft: &Path,
    target: &Path,
    pins: &Pins,
    accepted_indexes: &[String],
    log: &impl Fn(String),
) -> Result<usize, String> {
    let minecraft = minecraft.canonicalize().map_err(|_| cache_error())?;
    if !ordinary(&minecraft) || !ordinary(target) {
        return Err(cache_error());
    }
    let version = relative(&pins.version)
        .filter(|name| name.components().count() == 1)
        .ok_or_else(cache_error)?;
    if !safe_source_lookup(&minecraft, &pins.version) {
        return Err(cache_error());
    }
    let found = sources::find(&minecraft, pins)?;
    if !ordinary(&found.base) || !ordinary(&found.client) {
        return Err(cache_error());
    }
    let version_name = version.to_string_lossy();
    let versions = target.join("versions").join(&version);
    let mut count = copy_artifact(
        &found.client,
        &versions.join(format!("{version_name}.jar")),
        &pins.client_sha1,
        None,
    )?;
    let manifest = found.manifest.as_ref().and_then(|path| {
        pins.manifests
            .iter()
            .find_map(|expected| metadata(path, expected).map(|value| (path, expected, value)))
    });
    if let Some((path, checksum, manifest)) = manifest {
        count += copy_artifact(
            path,
            &versions.join(format!("{version_name}.json")),
            checksum,
            None,
        )?;
        if let Some(libraries) = manifest
            .get("libraries")
            .and_then(Value::as_array)
            .filter(|list| list.len() <= 4096)
        {
            for library in libraries {
                let downloads = &library["downloads"];
                let artifacts = std::iter::once(&downloads["artifact"]).chain(
                    downloads["classifiers"]
                        .as_object()
                        .into_iter()
                        .flat_map(|map| map.values()),
                );
                for artifact in artifacts {
                    let Some((name, hash)) =
                        artifact["path"].as_str().zip(artifact["sha1"].as_str())
                    else {
                        continue;
                    };
                    let Some(name) = relative(name) else { continue };
                    count += copy_artifact(
                        &found.base.join("libraries").join(&name),
                        &target.join("libraries").join(&name),
                        hash,
                        artifact["size"].as_u64(),
                    )?;
                }
            }
        }
        let index = &manifest["assetIndex"];
        if let Some((id, checksum)) = index["id"].as_str().zip(index["sha1"].as_str()) {
            if let Some(name) =
                relative(&format!("{id}.json")).filter(|path| path.components().count() == 1)
            {
                let path = found.base.join("assets/indexes").join(&name);
                let objects = metadata(&path, checksum)
                    .map(|value| (true, value))
                    .or_else(|| {
                        accepted_indexes.iter().take(128).find_map(|accepted| {
                            metadata(&path, accepted).map(|value| (false, value))
                        })
                    });
                if let Some((requested_index, objects)) = objects {
                    if requested_index {
                        count += copy_artifact(
                            &path,
                            &target.join("assets/indexes").join(name),
                            checksum,
                            index["size"].as_u64(),
                        )?;
                    }
                    if let Some(objects) = objects
                        .get("objects")
                        .and_then(Value::as_object)
                        .filter(|objects| objects.len() <= MAX_OBJECTS)
                    {
                        for object in objects.values() {
                            let Some(hash) = object["hash"].as_str().filter(|hash| sha1(hash))
                            else {
                                continue;
                            };
                            let name = Path::new(&hash[..2]).join(hash);
                            count += copy_artifact(
                                &found.base.join("assets/objects").join(&name),
                                &target.join("assets/objects").join(name),
                                hash,
                                object["size"].as_u64(),
                            )?;
                        }
                    }
                }
            }
        }
    }
    log(trf("Reused {count} existing game files. The provider will verify them and download missing or damaged files.", &[("count", &count.to_string())]));
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn checksum(bytes: &[u8]) -> String {
        format!("{:x}", Sha1::digest(bytes))
    }
    fn write(root: &Path, name: &str, bytes: &[u8]) {
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }

    #[test]
    fn reuses_verified_artifacts_without_copying_bad_libraries_or_personal_files() {
        let temp = tempfile::tempdir().unwrap();
        let donor = temp.path().join("donor");
        let target = temp.path().join("cache");
        let object_hash = checksum(b"sound fixture");
        let index =
            serde_json::to_vec(&json!({"objects":{"sound":{"hash":object_hash,"size":13}}}))
                .unwrap();
        let manifest = serde_json::to_vec(&json!({"id":"26.3","libraries":[
            {"downloads":{"artifact":{"path":"good/library.jar","sha1":checksum(b"good library"),"size":12}}},
            {"downloads":{"artifact":{"path":"bad/library.jar","sha1":checksum(b"real library"),"size":12}}},
            {"downloads":{"artifact":{"path":"../accounts.json","sha1":checksum(b"private fixture")}}}
        ],"assetIndex":{"id":"34","sha1":checksum(&index),"size":index.len()}})).unwrap();
        write(&donor, "versions/26.3/26.3.jar", b"client fixture");
        write(&donor, "versions/26.3/26.3.json", &manifest);
        write(&donor, "libraries/good/library.jar", b"good library");
        write(&donor, "libraries/bad/library.jar", b"tampered lib");
        write(&donor, "assets/indexes/34.json", &index);
        write(
            &donor,
            &format!("assets/objects/{}/{object_hash}", &object_hash[..2]),
            b"sound fixture",
        );
        write(&donor, "accounts.json", b"private fixture");
        write(&donor, "saves/personal-world", b"world fixture");
        let pins = Pins {
            version: "26.3".into(),
            client_sha1: checksum(b"client fixture"),
            manifests: vec![checksum(&manifest)],
        };
        assert_eq!(seed(&donor, &target, &pins, &[], &|_| {}).unwrap(), 5);
        assert_eq!(
            fs::read(target.join("libraries/good/library.jar")).unwrap(),
            b"good library"
        );
        assert!(!target.join("libraries/bad/library.jar").exists());
        assert!(!target.join("accounts.json").exists());
        assert!(!temp.path().join("accounts.json").exists());
        assert!(!target.join("saves").exists());
        assert_eq!(
            fs::read(donor.join("libraries/bad/library.jar")).unwrap(),
            b"tampered lib"
        );
        assert_eq!(seed(&donor, &target, &pins, &[], &|_| {}).unwrap(), 0);
    }

    #[test]
    fn never_overwrites_existing_cache_files_and_skips_a_changed_source() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let target = temp.path().join("target");
        fs::write(&source, b"valid").unwrap();
        fs::write(&target, b"existing").unwrap();
        assert_eq!(
            copy_artifact(&source, &target, &checksum(b"valid"), None).unwrap(),
            0
        );
        assert_eq!(fs::read(&target).unwrap(), b"existing");
        let absent = temp.path().join("absent");
        assert_eq!(
            copy_artifact(&source, &absent, &checksum(b"different"), None).unwrap(),
            0
        );
        assert!(!absent.exists());
    }

    #[test]
    fn accepted_newer_index_reuses_objects_without_replacing_the_requested_index() {
        let temp = tempfile::tempdir().unwrap();
        let donor = temp.path().join("donor");
        let target = temp.path().join("cache");
        let hash = checksum(b"same sound");
        let requested = br#"{"objects":{}}"#;
        let newer =
            serde_json::to_vec(&json!({"objects":{"sound":{"hash":hash,"size":10}}})).unwrap();
        let manifest = serde_json::to_vec(&json!({"id":"26.3","libraries":[],
            "assetIndex":{"id":"34","sha1":checksum(requested),"size":requested.len()}}))
        .unwrap();
        write(&donor, "versions/26.3/26.3.jar", b"client");
        write(&donor, "versions/26.3/26.3.json", &manifest);
        write(&donor, "assets/indexes/34.json", &newer);
        write(
            &donor,
            &format!("assets/objects/{}/{hash}", &hash[..2]),
            b"same sound",
        );
        let pins = Pins {
            version: "26.3".into(),
            client_sha1: checksum(b"client"),
            manifests: vec![checksum(&manifest)],
        };
        assert_eq!(seed(&donor, &target, &pins, &[], &|_| {}).unwrap(), 2);
        assert!(!target.join("assets/objects").exists());
        assert_eq!(
            seed(&donor, &target, &pins, &[checksum(&newer)], &|_| {}).unwrap(),
            1
        );
        assert_eq!(
            fs::read(target.join("assets/objects").join(&hash[..2]).join(&hash)).unwrap(),
            b"same sound"
        );
        assert!(!target.join("assets/indexes/34.json").exists());
        assert_eq!(
            fs::read(donor.join("assets/indexes/34.json")).unwrap(),
            newer
        );
    }
}
