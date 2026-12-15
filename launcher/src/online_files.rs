//! Read-only discovery of this player's compatible files. Detection never signs
//! in, downloads, executes a candidate program, or changes another installation.
use crate::i18n::tr;
use crate::online_setup::cache_reuse::{ordinary, safe_source_lookup, safe_tree};
use crate::sources::{self, Pins};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

const MAX_METADATA: u64 = 8 * 1024 * 1024;
const MAX_CANDIDATES: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Prepared { resources: PathBuf },
    Minecraft { root: PathBuf },
}

impl Source {
    pub fn folder(&self) -> &Path {
        match self {
            Self::Prepared { resources } => resources,
            Self::Minecraft { root } => root,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub source: Source,
    pub complete: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Detection {
    pub candidates: Vec<Candidate>,
    pub selected: Option<Source>,
}

impl Detection {
    pub fn source(&self) -> Option<&Source> {
        self.selected
            .as_ref()
            .filter(|selected| {
                self.candidates
                    .iter()
                    .any(|candidate| &candidate.source == *selected)
            })
            .or_else(|| {
                self.candidates
                    .iter()
                    .find(|candidate| matches!(candidate.source, Source::Prepared { .. }))
                    .map(|candidate| &candidate.source)
            })
            .or_else(|| {
                self.candidates
                    .iter()
                    .find(|candidate| candidate.complete)
                    .map(|candidate| &candidate.source)
            })
            .or_else(|| self.candidates.first().map(|candidate| &candidate.source))
    }

    pub fn folder(&self) -> Option<&Path> {
        self.source().map(Source::folder)
    }

    pub fn preferred_minecraft(&self) -> Option<PathBuf> {
        match self.source() {
            Some(Source::Minecraft { root }) => Some(root.clone()),
            _ => self
                .candidates
                .iter()
                .find_map(|candidate| match &candidate.source {
                    Source::Minecraft { root } => Some(root.clone()),
                    _ => None,
                }),
        }
    }

    pub fn prepared(&self) -> Option<PathBuf> {
        match self.source() {
            Some(Source::Prepared { resources }) => Some(resources.clone()),
            _ => None,
        }
    }

    pub fn message(&self) -> String {
        match self.source() {
            Some(Source::Prepared { .. }) => tr("Compatible prepared UGN resources were found. Sign-in and ownership checks are still required.").into(),
            Some(source) if self.candidates.iter().any(|candidate| &candidate.source == source && candidate.complete) => tr("Compatible local Minecraft files were found. Sign-in and ownership checks are still required.").into(),
            Some(_) => tr("A compatible Minecraft client was found, but some required files are missing or need repair. Only missing files will be obtained during account setup.").into(),
            None => tr("No compatible game files were found in the usual folders. Choose a game folder, or continue with account setup.").into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    version: u32,
    source: Source,
}

fn selection_path() -> Option<PathBuf> {
    crate::online_setup::config_path()?
        .parent()
        .map(|dir| dir.join("UGN-Game-Files.json"))
}

fn json(path: &Path, limit: u64) -> Option<Value> {
    if !ordinary(path)
        || !fs::symlink_metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= limit)
    {
        return None;
    }
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() > limit {
        return None;
    }
    serde_json::from_reader(file.take(limit)).ok()
}

fn clean_directory(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    // A user may deliberately relocate a launcher with a junction. Resolve that
    // root once; cycles fail here, and checks/copying use the physical location.
    let path = crate::backend::plain(path.canonicalize().ok()?);
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor).ok()?;
        if metadata.file_type().is_symlink() {
            return None;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                return None;
            }
        }
    }
    if !path.is_dir() {
        return None;
    }
    Some(path)
}

pub fn selection() -> Result<Option<Source>, String> {
    let Some(path) = selection_path() else {
        return Ok(None);
    };
    if !path.exists() {
        return Ok(None);
    }
    let value = json(&path, 64 * 1024).ok_or_else(|| {
        tr("The saved game-file folder is invalid. Choose the folder again.").to_string()
    })?;
    let saved: Selection = serde_json::from_value(value).map_err(|_| {
        tr("The saved game-file folder is invalid. Choose the folder again.").to_string()
    })?;
    if saved.version != 1 || !saved.source.folder().is_absolute() {
        return Err(tr("The saved game-file folder is invalid. Choose the folder again.").into());
    }
    Ok(Some(saved.source))
}

fn trusted_root() -> Result<(PathBuf, Pins), String> {
    let root = crate::preview::root().ok_or_else(crate::preview::missing_build)?;
    let lock = json(&root.join("research-lock.json"), MAX_METADATA)
        .and_then(|value| Pins::read(&value))
        .ok_or_else(|| tr("The bundled game-file version information is invalid.").to_string())?;
    Ok((root, lock))
}

fn digest(path: &Path, sha256: bool) -> Option<String> {
    if !ordinary(path)
        || !fs::symlink_metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= 2 * 1024 * 1024 * 1024)
    {
        return None;
    }
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if metadata.len() > 2 * 1024 * 1024 * 1024 {
        return None;
    }
    let mut reader = BufReader::new(file);
    let mut buffer = [0; 65536];
    if sha256 {
        let mut hash = Sha256::new();
        loop {
            let n = reader.read(&mut buffer).ok()?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        Some(format!("{:x}", hash.finalize()))
    } else {
        let mut hash = Sha1::new();
        loop {
            let n = reader.read(&mut buffer).ok()?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        Some(format!("{:x}", hash.finalize()))
    }
}

fn component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
}

fn complete_minecraft(found: &sources::Found) -> bool {
    let Some(manifest_path) = &found.manifest else {
        return false;
    };
    if !safe_tree(&found.base.join("libraries")) {
        return false;
    }
    let Some(manifest) = json(manifest_path, MAX_METADATA) else {
        return false;
    };
    let Ok(bytes) = fs::read(manifest_path) else {
        return false;
    };
    let unused_import = found.base.join(".ugn-read-only-detection-unused-import");
    if unused_import.exists()
        || !horizon_platform::prepare::artifacts::libraries_to_download(
            &found.base.join("libraries"),
            &bytes,
            &unused_import,
        )
        .is_empty()
    {
        return false;
    }
    let Some(index) = manifest.get("assetIndex") else {
        return false;
    };
    let Some(id) = index
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| component(id))
    else {
        return false;
    };
    let Some(expected) = index.get("sha1").and_then(Value::as_str) else {
        return false;
    };
    let path = found.base.join("assets/indexes").join(format!("{id}.json"));
    if digest(&path, false).as_deref() != Some(expected) {
        return false;
    }
    let Some(index) = json(&path, 32 * 1024 * 1024) else {
        return false;
    };
    let Some(objects) = index
        .get("objects")
        .and_then(Value::as_object)
        .filter(|objects| objects.len() <= 100_000)
    else {
        return false;
    };
    objects.values().all(|object| {
        let Some(hash) = object
            .get("hash")
            .and_then(Value::as_str)
            .filter(|hash| hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
        else {
            return false;
        };
        let path = found
            .base
            .join("assets/objects")
            .join(&hash[..2])
            .join(hash);
        digest(&path, false).is_some_and(|actual| actual.eq_ignore_ascii_case(hash))
    })
}

const CORE: &[&str] = &[
    "facts.json",
    "block-tags.json",
    "model-states.json",
    "cached-collision.nbt",
    "attributes.json",
    "block-behaviours.json",
    "command-registries.json",
    "commands.json",
    "creative-inventory.json",
    "damage-catalog.json",
    "damage-tags.json",
    "damage-types.json",
    "datafix-tables.json",
    "entity-models.json",
    "entity-types.json",
    "gameplay-facts.json",
    "items.json",
    "landing-definitions.json",
    "mob-data.json",
    "movement-properties.nbt",
    "occlusion.nbt",
    "player-float-ids.json",
    "registries.json",
    "render-definitions.json",
];

fn valid_json(path: &Path) -> bool {
    if !ordinary(path)
        || !fs::symlink_metadata(path).is_ok_and(|metadata| {
            metadata.is_file() && metadata.len() > 0 && metadata.len() <= 256 * 1024 * 1024
        })
    {
        return false;
    }
    let Ok(file) = File::open(path) else {
        return false;
    };
    if !file
        .metadata()
        .is_ok_and(|metadata| metadata.len() > 0 && metadata.len() <= 256 * 1024 * 1024)
    {
        return false;
    }
    let mut values = serde_json::Deserializer::from_reader(BufReader::new(file))
        .into_iter::<serde::de::IgnoredAny>();
    matches!(values.next(), Some(Ok(_))) && values.next().is_none()
}

fn prepared_for(root: &Path, resources: &Path) -> bool {
    let Some(resources) = clean_directory(resources) else {
        return false;
    };
    let manifest_path = resources.join("horizon-resources.json");
    if !ordinary(&manifest_path)
        || !fs::symlink_metadata(&manifest_path).is_ok_and(|metadata| metadata.is_file())
        || !safe_tree(&resources)
    {
        return false;
    }
    let Some(lock) = json(&root.join("research-lock.json"), MAX_METADATA) else {
        return false;
    };
    // These public digest mappings were independently verified from the pinned
    // 26.3 jars. Other source variants must be prepared from their own raw files.
    if lock.pointer("/minecraft/version").and_then(Value::as_str) != Some("26.3")
        || lock
            .pointer("/minecraft/client_sha1")
            .and_then(Value::as_str)
            != Some("e877b6a07acd633fb3bb475002175cec036e7b87")
        || lock
            .pointer("/minecraft/server_sha1")
            .and_then(Value::as_str)
            != Some("33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c")
    {
        return false;
    }
    let Some(manifest) = json(&resources.join("horizon-resources.json"), MAX_METADATA) else {
        return false;
    };
    if manifest.get("client_sha256").and_then(Value::as_str)
        != Some("4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d")
        || manifest.get("server_sha256").and_then(Value::as_str)
            != Some("a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6")
        || !horizon_platform::prepare::check(root, &resources)
            .is_ok_and(|missing| missing.is_empty())
    {
        return false;
    }
    for name in CORE {
        let path = resources.join(name);
        if !path
            .metadata()
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
            || (name.ends_with(".json") && !valid_json(&path))
        {
            return false;
        }
    }
    for (key, name) in [
        ("facts_sha256", "facts.json"),
        ("block_tags_sha256", "block-tags.json"),
        ("model_states_sha256", "model-states.json"),
        ("collision_sha256", "cached-collision.nbt"),
    ] {
        if manifest.get(key).and_then(Value::as_str)
            != digest(&resources.join(name), true).as_deref()
        {
            return false;
        }
    }
    for key in [
        "health_files_sha256",
        "motion_files_sha256",
        "render_files_sha256",
    ] {
        let Some(files) = manifest
            .get(key)
            .and_then(Value::as_object)
            .filter(|files| !files.is_empty() && files.len() <= 64)
        else {
            return false;
        };
        for (name, expected) in files {
            if !component(name)
                || expected.as_str() != digest(&resources.join(name), true).as_deref()
            {
                return false;
            }
        }
    }
    true
}

pub fn prepared_valid(resources: &Path) -> bool {
    trusted_root().is_ok_and(|(root, _)| prepared_for(&root, resources))
}

fn prepared_locations(base: &Path, version: &str) -> Vec<PathBuf> {
    vec![
        base.to_path_buf(),
        base.join(".local/horizon-client").join(version),
        base.join("horizon-client").join(version),
    ]
}

fn known_candidates(root: &Path, version: &str) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let mut minecraft = Vec::new();
    let mut prepared = prepared_locations(root, version);
    if let Some(folders) = sources::Folders::current() {
        minecraft.extend(
            sources::known_folders(sources::Os::current(), &folders)
                .into_iter()
                .map(|(_, path)| path),
        );
    }
    if let Some(local) = dirs::data_local_dir() {
        for name in [
            "UGN Worlds Launcher",
            "UGN-Worlds-Complete-PC",
            "UGN Worlds Preview 1",
            "UGN Worlds Preview 1/UGN-Worlds-Online-Preview-Windows-x64",
        ] {
            prepared.extend(prepared_locations(
                &local.join("Programs").join(name),
                version,
            ));
        }
    }
    if let Some(config) = crate::online_setup::config_path() {
        let profile = config.parent().unwrap_or(root);
        minecraft.push(profile.join("data/launcher/minecraft"));
        let mut versions = vec![profile.join("data/launcher/versions")];
        if let Some(value) = json(&config, 64 * 1024) {
            if let Some(home) = value
                .get("launcher_home")
                .and_then(Value::as_str)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
            {
                minecraft.push(home.join("minecraft"));
                versions.push(home.join("versions"));
            }
        }
        for versions in versions {
            if clean_directory(&versions).is_none() {
                continue;
            }
            for entry in fs::read_dir(versions)
                .into_iter()
                .flatten()
                .flatten()
                .take(MAX_CANDIDATES)
            {
                if clean_directory(&entry.path()).is_some()
                    && entry.path().join(".installed").is_file()
                {
                    prepared.extend(prepared_locations(&entry.path(), version));
                }
            }
        }
    }
    (minecraft, prepared)
}

fn scan(
    root: &Path,
    pins: &Pins,
    selected: Option<Source>,
    minecraft: Vec<PathBuf>,
    prepared: Vec<PathBuf>,
) -> Detection {
    let mut report = Detection {
        selected,
        ..Default::default()
    };
    let mut seen = HashSet::new();
    for path in prepared.into_iter().take(MAX_CANDIDATES) {
        let Some(path) = clean_directory(&path) else {
            continue;
        };
        if seen.insert(path.clone()) && prepared_for(root, &path) {
            report.candidates.push(Candidate {
                source: Source::Prepared { resources: path },
                complete: true,
            });
        }
    }
    seen.clear();
    for directory in minecraft.into_iter().take(MAX_CANDIDATES) {
        let Some(directory) = clean_directory(&directory) else {
            continue;
        };
        if !seen.insert(directory.clone()) {
            continue;
        }
        if !safe_source_lookup(&directory, &pins.version) {
            continue;
        }
        if let Ok(found) = sources::find(&directory, pins) {
            let complete = complete_minecraft(&found);
            let source = Source::Minecraft {
                root: crate::backend::plain(found.base),
            };
            if !report
                .candidates
                .iter()
                .any(|candidate| candidate.source == source)
            {
                report.candidates.push(Candidate { source, complete });
            }
        }
    }
    report
}

fn inspect(chosen: Option<Source>) -> Result<Detection, String> {
    let (root, pins) = trusted_root()?;
    let (mut minecraft, mut prepared) = known_candidates(&root, &pins.version);
    if let Some(source) = &chosen {
        match source {
            Source::Prepared { resources } => {
                prepared.insert(0, resources.clone());
            }
            Source::Minecraft { root } => {
                minecraft.insert(0, root.clone());
            }
        }
    }
    Ok(scan(&root, &pins, chosen, minecraft, prepared))
}

pub fn detect() -> Result<Detection, String> {
    inspect(selection().ok().flatten())
}

pub fn select_folder(folder: &Path) -> Result<Detection, String> {
    let folder = clean_directory(folder).ok_or_else(|| {
        tr("Choose an existing game folder without linked or inaccessible parent folders.")
            .to_string()
    })?;
    let (root, pins) = trusted_root()?;
    let prepared = prepared_locations(&folder, &pins.version);
    let minecraft = folder.ancestors().take(4).map(Path::to_path_buf).collect();
    let report = scan(&root, &pins, None, minecraft, prepared);
    let source = report.source().cloned().ok_or_else(|| tr("The selected folder does not contain compatible game files for this UGN version. Choose its game or prepared-resources folder.").to_string())?;
    let path = selection_path()
        .ok_or_else(|| tr("The Windows local application folder is unavailable.").to_string())?;
    let parent = path
        .parent()
        .ok_or_else(|| tr("The Windows local application folder is unavailable.").to_string())?;
    fs::create_dir_all(parent)
        .map_err(|_| tr("The game-file folder selection could not be saved.").to_string())?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|_| tr("The game-file folder selection could not be saved.").to_string())?;
    let data = serde_json::to_vec_pretty(&Selection {
        version: 1,
        source: source.clone(),
    })
    .map_err(|_| tr("The game-file folder selection could not be saved.").to_string())?;
    temporary
        .write_all(&data)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|_| tr("The game-file folder selection could not be saved.").to_string())?;
    temporary
        .persist(path)
        .map_err(|_| tr("The game-file folder selection could not be saved.").to_string())?;
    inspect(Some(source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(root: &Path, name: &str, bytes: &[u8]) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn detects_pinned_files_without_writing_and_does_not_accept_wrong_or_partial_assets_as_complete(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("game");
        let asset = b"original test sound";
        let hash = format!("{:x}", Sha1::digest(asset));
        let index =
            serde_json::to_vec(&json!({"objects":{"test/sound":{"hash":hash,"size":asset.len()}}}))
                .unwrap();
        let manifest = serde_json::to_vec(&json!({"id":"26.3","libraries":[],"assetIndex":{"id":"test","sha1":format!("{:x}",Sha1::digest(&index))}})).unwrap();
        let client = b"original test client fixture";
        let pins = Pins {
            version: "26.3".into(),
            client_sha1: format!("{:x}", Sha1::digest(client)),
            manifests: vec![format!("{:x}", Sha1::digest(&manifest))],
        };
        write(&base, "versions/26.3/26.3.jar", client);
        write(&base, "versions/26.3/26.3.json", &manifest);
        write(&base, "assets/indexes/test.json", &index);
        write(
            &base,
            &format!("assets/objects/{}/{}", &hash[..2], hash),
            asset,
        );
        let before = fs::read(base.join("versions/26.3/26.3.jar")).unwrap();
        let report = scan(temp.path(), &pins, None, vec![base.clone()], Vec::new());
        assert_eq!(report.preferred_minecraft(), Some(base.clone()));
        assert!(report.candidates[0].complete);
        assert!(!base.join(".ugn-read-only-detection-unused-import").exists());
        assert_eq!(
            fs::read(base.join("versions/26.3/26.3.jar")).unwrap(),
            before
        );
        fs::remove_file(base.join(format!("assets/objects/{}/{}", &hash[..2], hash))).unwrap();
        let incomplete = scan(temp.path(), &pins, None, vec![base.clone()], Vec::new());
        assert!(incomplete.preferred_minecraft().is_some());
        assert!(!incomplete.candidates[0].complete);
        write(&base, "versions/26.3/26.3.jar", b"wrong release");
        assert!(scan(temp.path(), &pins, None, vec![base], Vec::new())
            .source()
            .is_none());
    }

    #[test]
    fn a_matching_version_label_alone_never_makes_a_prepared_folder_reusable() {
        let temp = tempfile::tempdir().unwrap();
        let resources = temp.path().join("resources");
        write(temp.path(), "research-lock.json", br#"{"minecraft":{"version":"26.3","java_major":25,"client_sha1":"e877b6a07acd633fb3bb475002175cec036e7b87","server_sha1":"33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c"}}"#);
        write(&resources, "horizon-resources.json", br#"{"schema":7,"minecraft":"26.3","client_sha256":"4508d006323f24fa02876310c192d739af56516eb259000ac50f0909a68c9a2d","server_sha256":"a362163eec5d1612d520772bc16e5b39c09e3b234fdc045f56bf544284ee8ae6"}"#);
        assert!(!prepared_for(temp.path(), &resources));
        assert!(!resources.join("horizon-data.bin").exists());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn linked_client_and_manifest_children_are_rejected_before_detection() {
        let temp = tempfile::tempdir().unwrap();
        let game = temp.path().join("game");
        let external = temp.path().join("external-fixture");
        let client = b"original independent client fixture";
        let metadata = b"{}";
        write(&external, "client.fixture", client);
        write(&external, "manifest.fixture", metadata);
        write(&game, "versions/26.3/26.3.jar", client);
        let pins = Pins {
            version: "26.3".into(),
            client_sha1: format!("{:x}", Sha1::digest(client)),
            manifests: vec![format!("{:x}", Sha1::digest(metadata))],
        };
        let detected = || scan(temp.path(), &pins, None, vec![game.clone()], Vec::new());
        assert!(detected().source().is_some());
        let jar = game.join("versions/26.3/26.3.jar");
        fs::remove_file(&jar).unwrap();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(external.join("client.fixture"), &jar);
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(external.join("client.fixture"), &jar);
        if let Err(error) = linked {
            #[cfg(windows)]
            if error.kind() == std::io::ErrorKind::PermissionDenied
                || error.raw_os_error() == Some(1314)
            {
                eprintln!("Windows does not permit the file-link fixture without Developer Mode; no elevation was requested.");
                return;
            }
            panic!("Could not create the test file link: {error}");
        }
        assert!(detected().source().is_none());
        assert!(!safe_tree(&game));
        fs::remove_file(&jar).unwrap();
        fs::write(&jar, client).unwrap();
        for name in [
            "versions/26.3/26.3.json",
            "configs/json/minecraft/26.3.json",
        ] {
            let path = game.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(external.join("manifest.fixture"), &path).unwrap();
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(external.join("manifest.fixture"), &path).unwrap();
            assert!(detected().source().is_none());
            assert!(json(&path, MAX_METADATA).is_none());
            assert!(digest(&path, false).is_none());
            fs::remove_file(path).unwrap();
        }
        assert_eq!(fs::read(external.join("client.fixture")).unwrap(), client);
        assert_eq!(
            fs::read(external.join("manifest.fixture")).unwrap(),
            metadata
        );
    }
}
