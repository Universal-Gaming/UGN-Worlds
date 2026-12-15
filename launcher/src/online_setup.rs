//! First-run setup through the unchanged provider's supported public commands.
//! Credentials are handled only by that provider; this module writes path metadata.
use crate::i18n::tr;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) mod cache_reuse;
mod resource_reuse;

const BASE: &str = "nightly-2026-12-13-7ec3f5b";
const INSTANCE_NAME: &str = "UGN Worlds Online";
const LIMIT: u64 = 1024 * 1024;

fn account_ready(response: &Value) -> bool {
    response.get("owner").and_then(Value::as_bool) == Some(true)
        && response
            .get("accounts")
            .and_then(Value::as_array)
            .is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.get("selected").and_then(Value::as_bool) == Some(true))
            })
}

fn returned_import(response: &Value) -> Option<&str> {
    response.get("imported").and_then(Value::as_str)
}

fn created_instance(response: &Value) -> Option<&str> {
    response.get("id").and_then(Value::as_str)
}

fn listed_instance(response: &Value) -> Result<Option<&str>, String> {
    let rows = response
        .as_array()
        .ok_or_else(|| tr("The provider returned an invalid instance list.").to_string())?;
    Ok(rows
        .iter()
        .find(|row| row.get("name").and_then(Value::as_str) == Some(INSTANCE_NAME))
        .and_then(created_instance))
}

fn unlinked(metadata: &fs::Metadata) -> bool {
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
    true
}

/// Public metadata only. Account stores and worlds live in separate provider folders.
pub fn config_path() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("UGN_ONLINE_SETUP_HOME").filter(|value| !value.is_empty())
    {
        let home = PathBuf::from(home);
        return home
            .is_absolute()
            .then(|| home.join("UGN-Online-Provider.json"));
    }
    if cfg!(test) {
        return Some(
            crate::data_location::test_home().join("online-setup/UGN-Online-Provider.json"),
        );
    }
    dirs::data_local_dir().map(|home| home.join("UGN Worlds/Online/UGN-Online-Provider.json"))
}

/// A cheap UI affordance; each action verifies the executable again on its worker.
pub fn available() -> bool {
    crate::preview::root().is_some_and(|root| {
        root.join("compatibility-provider/horizon-launcher.exe")
            .is_file()
            && root.join("horizon-client.exe").is_file()
    })
}

fn hash(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|_| tr("A required UGN setup file cannot be read."))?;
    let mut digest = Sha256::new();
    let mut block = [0; 65536];
    loop {
        let count = file
            .read(&mut block)
            .map_err(|_| tr("A required UGN setup file cannot be read."))?;
        if count == 0 {
            break;
        }
        digest.update(&block[..count]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

struct Setup {
    root: PathBuf,
    profile: PathBuf,
    provider: PathBuf,
    game_sha256: String,
}

impl Setup {
    fn new() -> Result<Self, String> {
        let root = crate::preview::root().ok_or_else(crate::preview::missing_build)?;
        let provider = root.join("compatibility-provider/horizon-launcher.exe");
        if hash(&provider)? != crate::online_provider::PROVIDER_SHA256 {
            return Err(tr("Restore the verified unchanged Horizon 0.2.110 provider before setting up online play.").into());
        }
        let profile = config_path()
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .ok_or_else(|| {
                tr("The Windows local application folder is unavailable.").to_string()
            })?;
        let game_sha256 = hash(&root.join("horizon-client.exe"))?;
        if hash(&root.join("UGN-Worlds.exe"))? != game_sha256 {
            return Err(tr(
                "The bundled UGN game aliases do not match. Restore the complete installation.",
            )
            .into());
        }
        Ok(Self {
            root,
            profile,
            provider,
            game_sha256,
        })
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.provider);
        command.current_dir(self.provider.parent().unwrap());
        for (key, _) in std::env::vars_os() {
            let upper = key.to_string_lossy().to_ascii_uppercase();
            if upper.starts_with("HORIZON_")
                || upper.starts_with("UGN_")
                || upper.starts_with("XDG_")
            {
                command.env_remove(key);
            }
        }
        for (key, relative) in [
            ("HORIZON_LAUNCHER_HOME", "data/launcher"),
            ("HORIZON_HOME", "data/game"),
            ("HORIZON_LAUNCHER_LOCATION_FILE", "location.json"),
            ("XDG_DATA_HOME", "xdg-data"),
            ("XDG_CONFIG_HOME", "xdg-config"),
            ("XDG_CACHE_HOME", "xdg-cache"),
            ("XDG_RUNTIME_DIR", "xdg-runtime"),
            ("HORIZON_LAUNCHER_TRASH", "trash"),
            ("HORIZON_LAUNCHER_CLIPBOARD", "clipboard"),
            ("HORIZON_LAUNCHER_DESKTOP", "desktop"),
        ] {
            command.env(key, self.profile.join(relative));
        }
        command
            .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1")
            .env("HORIZON_TELEMETRY_URL", "off")
            .env("HORIZON_NO_HEARTBEAT", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        command
    }

    fn output(&self, args: &[&str], step: &str) -> Result<Value, String> {
        // Public CLI output stays in memory and is never logged. In particular,
        // only readiness booleans from account list are inspected by the caller.
        let output = self
            .command()
            .args(["--json"])
            .args(args)
            .stdout(Stdio::piped())
            .output()
            .map_err(|_| tr("The approved provider could not be started.").to_string())?;
        if !output.status.success() {
            return Err(format!(
                "{} {}",
                tr("Online setup could not complete this step:"),
                step
            ));
        }
        if output.stdout.len() > LIMIT as usize {
            return Err(
                tr("The online provider returned an unexpectedly large setup response.").into(),
            );
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|_| tr("The online provider returned an invalid setup response.").into())
    }

    fn run(&self, args: &[&str], step: &str) -> Result<(), String> {
        let status = self
            .command()
            .args(args)
            .status()
            .map_err(|_| tr("The approved provider could not be started.").to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!(
                "{} {}",
                tr("Online setup could not complete this step:"),
                step
            ))
        }
    }

    fn initialize(&self) -> Result<(), String> {
        for relative in [
            "data/launcher",
            "data/game",
            "xdg-data",
            "xdg-config",
            "xdg-cache",
            "xdg-runtime",
            "trash",
            "clipboard",
            "desktop",
        ] {
            fs::create_dir_all(self.profile.join(relative))
                .map_err(|_| tr("The isolated online profile cannot be created.").to_string())?;
        }
        self.run(
            &["settings", "install-new-versions", "off"],
            tr("Disable automatic game installation"),
        )?;
        self.run(
            &["settings", "prune-old-versions", "off"],
            tr("Disable automatic game removal"),
        )
    }

    fn installed(&self) -> Result<Vec<String>, String> {
        // Even the provider's versions command can warm installed clients.
        // Inspect public markers first, without running any provider command.
        let directory = self.profile.join("data/launcher/versions");
        match fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Ok(metadata) if metadata.is_dir() && unlinked(&metadata) => {}
            _ => return Err(tr("The online version folder is inaccessible or linked.").into()),
        }
        let mut installed = Vec::new();
        for entry in fs::read_dir(&directory)
            .map_err(|_| tr("The online version folder cannot be inspected.").to_string())?
        {
            let entry = entry
                .map_err(|_| tr("The online version folder cannot be inspected.").to_string())?;
            let metadata = fs::symlink_metadata(entry.path())
                .map_err(|_| tr("An online version cannot be inspected.").to_string())?;
            if !unlinked(&metadata) {
                return Err(tr("Linked online versions are refused.").into());
            }
            if !metadata.is_dir() {
                continue;
            }
            match fs::symlink_metadata(entry.path().join(".installed")) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Ok(marker) if marker.is_file() && unlinked(&marker) => {
                    installed.push(
                        entry
                            .file_name()
                            .into_string()
                            .map_err(|_| tr("An online version name is invalid.").to_string())?,
                    );
                }
                _ => return Err(tr("An online version marker cannot be inspected.").into()),
            }
        }
        Ok(installed)
    }

    fn matches_import(&self, tag: &str) -> bool {
        let suffix = &self.game_sha256[..7];
        tag.len() == 27
            && tag.starts_with("imported-")
            && tag.ends_with(&format!("-{suffix}"))
            && tag
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    }

    fn no_other_games(&self, permit_base: bool) -> Result<Vec<String>, String> {
        let installed = self.installed()?;
        if installed
            .iter()
            .any(|tag| !self.matches_import(tag) && !(permit_base && tag == BASE))
        {
            return Err(tr("Online setup found a different game in its isolated profile. Remove it with the provider's supported tools before continuing.").into());
        }
        if installed.iter().any(|tag| tag == BASE)
            && self
                .profile
                .join("data/launcher/versions")
                .join(BASE)
                .join(".local/horizon-client/26.3/horizon-resources.json")
                .exists()
        {
            return Err(tr("The temporary compatibility base was prepared separately. Remove that base with the provider's supported tools before continuing UGN setup.").into());
        }
        for tag in installed.iter().filter(|tag| self.matches_import(tag)) {
            let version = self.profile.join("data/launcher/versions").join(tag);
            let record = File::open(version.join("imported.json"))
                .map_err(|_| tr("The existing UGN import cannot be verified.").to_string())?;
            let record: Value = serde_json::from_reader(record.take(LIMIT))
                .map_err(|_| tr("The existing UGN import cannot be verified.").to_string())?;
            if record.get("base").and_then(Value::as_str) != Some(BASE)
                || record.get("sha256").and_then(Value::as_str) != Some(self.game_sha256.as_str())
                || hash(&version.join("horizon-client.exe"))? != self.game_sha256
            {
                return Err(tr("The existing UGN import does not match the bundled game. Restore it with the provider's supported tools.").into());
            }
        }
        Ok(installed)
    }
}

/// Call on a worker after the player chooses account setup. Spawning is the UI's job.
/// An incomplete base is refused here so account-UI warm-up cannot execute it.
pub fn account_command() -> Result<Command, String> {
    let setup = Setup::new()?;
    setup.initialize()?;
    // Recover an interrupted support download before entering account UI. A
    // temporary base is never left available for the provider's GUI warm-up.
    if setup.no_other_games(true)?.iter().any(|tag| tag == BASE) {
        setup.run(
            &["remove", BASE],
            tr("Remove interrupted compatibility support"),
        )?;
    }
    setup.no_other_games(false)?;
    Ok(setup.command())
}

/// Complete setup after the player signs in normally and closes the provider UI.
/// This function may download and prepare files; run it on a background worker.
pub fn finish(log: impl Fn(String)) -> Result<(), String> {
    let setup = Setup::new()?;
    setup.initialize()?;
    let _lease = crate::backend::lock_update(&setup.profile.join("setup.lock"))
        .map_err(|_| tr("Online setup is already running in another UGN launcher. Finish that setup before retrying here.").to_string())?;
    let account = setup.output(&["account", "list"], tr("Check the provider account"))?;
    if !account_ready(&account) {
        return Err(tr("Sign in through Manage online account using an account that owns Minecraft: Java Edition, then finish online setup.").into());
    }
    let installed = setup.no_other_games(true)?;
    let imported = if let Some(tag) = installed.iter().find(|tag| setup.matches_import(tag)) {
        tag.clone()
    } else {
        log(tr("Installing verified public compatibility support. Private game resources will be prepared only on this PC.").into());
        if !installed.iter().any(|tag| tag == BASE) {
            setup.run(&["install", BASE], tr("Install compatibility support"))?;
        }
        let program = setup.root.join("horizon-client.exe");
        let program = program
            .to_str()
            .ok_or_else(|| tr("The UGN installation path is not valid Unicode.").to_string())?;
        let response = setup.output(
            &[
                "import-build",
                program,
                "--version",
                BASE,
                "--trust-unsigned",
            ],
            tr("Import the bundled UGN game"),
        )?;
        returned_import(&response)
            .filter(|tag| setup.matches_import(tag))
            .ok_or_else(|| tr("The provider did not return the pinned UGN import.").to_string())?
            .to_string()
    };
    // A completed import is self-contained; only the actual UGN game is prepared.
    if setup.installed()?.iter().any(|tag| tag == BASE) {
        setup.run(
            &["remove", BASE],
            tr("Remove the temporary compatibility base"),
        )?;
    }
    let list = setup.output(&["instance", "list"], tr("Read online instances"))?;
    let instance = listed_instance(&list)?.map(str::to_string);
    let instance = match instance {
        Some(id) => id,
        None => {
            let made = setup.output(
                &["instance", "create", INSTANCE_NAME],
                tr("Create the UGN online instance"),
            )?;
            created_instance(&made)
                .ok_or_else(|| tr("The provider did not return the new UGN instance.").to_string())?
                .to_string()
        }
    };
    setup.run(
        &["instance", "version", &instance, &imported],
        tr("Pin the UGN online instance"),
    )?;
    log(tr("Detecting compatible game files already on this PC…").into());
    let detected = crate::online_files::detect()?;
    let imported_root = setup.profile.join("data/launcher/versions").join(&imported);
    let reused = if let Some(resources) = detected.prepared() {
        log(tr(
            "Reusing compatible prepared UGN resources. The original installation stays unchanged.",
        )
        .into());
        resource_reuse::reuse(&resources, &imported_root)?
    } else {
        false
    };
    if !reused {
        if let Some(minecraft) = detected.preferred_minecraft() {
            let lock: Value = serde_json::from_reader(
                File::open(setup.root.join("research-lock.json"))
                    .map_err(|_| tr("A required UGN setup file cannot be read.").to_string())?,
            )
            .map_err(|_| tr("A required UGN setup file cannot be read.").to_string())?;
            let pins = crate::sources::Pins::read(&lock)
                .ok_or_else(|| tr("A required UGN setup file cannot be read.").to_string())?;
            let accepted_indexes: Vec<String> = lock
                .pointer("/minecraft/accepted_asset_index_sha1")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            cache_reuse::seed(
                &minecraft,
                &setup.profile.join("data/launcher/minecraft"),
                &pins,
                &accepted_indexes,
                &log,
            )?;
        }
        log(tr("Preparing your licensed resources. Existing matching files are reused; the provider obtains only missing files and any required Java runtime.").into());
        setup.run(
            &["prepare", "--version", &imported, "--download"],
            tr("Prepare licensed game resources; check sign-in and network access, then retry"),
        )?;
    }
    setup.no_other_games(false)?;
    let path = config_path().unwrap();
    let value = json!({"version":1, "provider":setup.provider, "provider_sha256":crate::online_provider::PROVIDER_SHA256,
        "launcher_home":setup.profile.join("data/launcher"), "game_home":setup.profile.join("data/game"),
        "location_file":setup.profile.join("location.json"), "xdg_data_home":setup.profile.join("xdg-data"),
        "xdg_config_home":setup.profile.join("xdg-config"), "xdg_cache_home":setup.profile.join("xdg-cache"),
        "trash":setup.profile.join("trash"), "clipboard":setup.profile.join("clipboard"), "desktop":setup.profile.join("desktop"),
        "imported_tag":imported, "instance":instance, "game_sha256":setup.game_sha256, "base_tag":BASE});
    let mut pending = tempfile::NamedTempFile::new_in(&setup.profile)
        .map_err(|_| tr("Online path metadata cannot be written.").to_string())?;
    pending
        .write_all(&serde_json::to_vec_pretty(&value).unwrap())
        .map_err(|_| tr("Online path metadata cannot be written.").to_string())?;
    crate::online_provider::validate_description(pending.path())?;
    pending
        .persist(&path)
        .map_err(|_| tr("Online path metadata cannot be saved.").to_string())?;
    log(tr("Online installation is prepared. Refresh online status, then choose Play or Join UGN server.").into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_unchanged_provider_public_cli_shapes() {
        let account: Value = serde_json::from_str(r#"{"accounts":[{"selected":true,"authentication":{"state":"ready"}}],"sign_in_configured":true,"owner":true}"#).unwrap();
        assert!(account_ready(&account));
        let imported: Value =
            serde_json::from_str(r#"{"imported":"imported-2026-12-15-fc85cdf","prepared":false}"#)
                .unwrap();
        assert_eq!(
            returned_import(&imported),
            Some("imported-2026-12-15-fc85cdf")
        );
        let created: Value = serde_json::from_str(
            r#"{"id":"ugn-worlds-online","name":"UGN Worlds Online","java":null}"#,
        )
        .unwrap();
        assert_eq!(created_instance(&created), Some("ugn-worlds-online"));
        let listed: Value = serde_json::from_str(r#"[{"id":"horizon","name":"Default"},{"id":"ugn-worlds-online","name":"UGN Worlds Online"}]"#).unwrap();
        assert_eq!(listed_instance(&listed).unwrap(), Some("ugn-worlds-online"));
    }

    #[test]
    fn wrong_account_import_and_instance_response_shapes_are_refused() {
        assert!(!account_ready(
            &json!({"signed_in":true,"owns_minecraft":true})
        ));
        assert!(!account_ready(
            &json!({"owner":true,"accounts":[{"selected":false}]})
        ));
        assert!(returned_import(&json!({"installed":"imported-2026-12-15-fc85cdf"})).is_none());
        assert!(created_instance(&json!({"instance":{"id":"ugn-worlds-online"}})).is_none());
        assert!(listed_instance(&json!({"instances":[]})).is_err());
    }

    #[test]
    fn inspects_public_markers_without_starting_a_provider_that_could_warm_games() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("data/launcher/versions").join(BASE);
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(".installed"), b"").unwrap();
        let setup = Setup {
            root: temp.path().into(),
            profile: temp.path().into(),
            provider: temp.path().join("must-not-be-executed.exe"),
            game_sha256: "0".repeat(64),
        };
        assert_eq!(setup.installed().unwrap(), vec![BASE]);
        let resources = base.join(".local/horizon-client/26.3");
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join("horizon-resources.json"), b"{}").unwrap();
        assert!(setup.no_other_games(true).is_err());
    }
}
