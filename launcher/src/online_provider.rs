//! Explicit delegation to the user-approved, unchanged official provider. This
//! module reads public installation metadata only. It never reads account stores,
//! copies a provider client ID, or handles a Microsoft/Minecraft credential.
use crate::i18n::tr;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

pub const CONFIG_ENV: &str = "UGN_ONLINE_PROVIDER_CONFIG";
pub const CONFIG_FILE: &str = "UGN-Online-Provider.json";
pub const PROVIDER_SHA256: &str =
    "4fa633631efbe21919f08ef38f763fcaf2471095a2f4fc1227d3b8060cdc4d3c";

const NOT_CONFIGURED: &str = "Online play is not configured. Set up the approved unchanged Horizon provider and pinned UGN import first.";
const INVALID_CONFIG: &str = "The online-provider configuration is invalid. Use absolute isolated paths and a pinned imported UGN build.";
const INVALID_PROVIDER: &str = "The approved online provider is missing or its SHA-256 does not match the approved version. Restore the verified unchanged Horizon 0.2.110 provider.";
const INVALID_GAME: &str = "The imported UGN game is missing or its SHA-256 or import record does not match. Reimport and pin the verified UGN build.";
const INVALID_INSTANCE: &str = "The online instance must be native, pinned to the imported UGN build, and free of added mods, launch hooks and environment overrides.";
const INVALID_SETTINGS: &str = "The online provider must keep automatic installation and pruning off, with no extra game arguments.";
const INVALID_ADDRESS: &str = "Enter a valid server hostname or IP address, with an optional port.";
const REDIRECTED_ADDRESS: &str = "The provider's saved server list redirects this address. Correct that entry before joining the UGN server.";
const UNSAFE_ACCOUNT_PROFILE: &str = "Manage online account requires a provider profile containing only the pinned UGN import. Remove other installed game builds with the provider's supported tools first.";

/// Installation readiness, never an assertion that an account owns the game or
/// that an online session/server connection has succeeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigurationStatus {
    NotConfigured,
    Available,
    Invalid(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Missing,
    Configuration,
    Provider,
    Game,
    Instance,
    Settings,
    Address,
    Destination,
    AccountProfile,
}
impl Failure {
    fn message(self) -> String {
        tr(match self {
            Self::Missing => NOT_CONFIGURED,
            Self::Configuration => INVALID_CONFIG,
            Self::Provider => INVALID_PROVIDER,
            Self::Game => INVALID_GAME,
            Self::Instance => INVALID_INSTANCE,
            Self::Settings => INVALID_SETTINGS,
            Self::Address => INVALID_ADDRESS,
            Self::Destination => REDIRECTED_ADDRESS,
            Self::AccountProfile => UNSAFE_ACCOUNT_PROFILE,
        })
        .into()
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    version: u32,
    provider: PathBuf,
    provider_sha256: String,
    launcher_home: PathBuf,
    game_home: PathBuf,
    location_file: PathBuf,
    xdg_data_home: PathBuf,
    xdg_config_home: PathBuf,
    xdg_cache_home: PathBuf,
    trash: PathBuf,
    clipboard: PathBuf,
    desktop: PathBuf,
    imported_tag: String,
    instance: String,
    game_sha256: String,
    base_tag: String,
}

/// A validated public installation description. Creating a launch command checks
/// it again, including both executables, so a cached UI status is never trusted.
pub struct Provider {
    config: Config,
    approved_hash: String,
}

/// Blocking filesystem/hash work: call from a worker, never the drawing thread.
pub fn configuration_status() -> ConfigurationStatus {
    match load_checked() {
        Ok(_) => ConfigurationStatus::Available,
        Err(Failure::Missing) => ConfigurationStatus::NotConfigured,
        Err(error) => ConfigurationStatus::Invalid(error.message()),
    }
}

/// Blocking public-metadata validation. No account or credential is inspected.
pub fn load() -> Result<Provider, String> {
    load_checked().map_err(Failure::message)
}

/// Check a newly prepared public description before it replaces the active one.
pub(crate) fn validate_description(path: &Path) -> Result<(), String> {
    from_path(path, PROVIDER_SHA256)
        .map(|_| ())
        .map_err(Failure::message)
}

/// Build a normal authenticated provider Play invocation for an explicit server.
/// This does not spawn a process, sign in, or modify the server/account settings.
pub fn command(address: &str) -> Result<Command, String> {
    validate_address(address).map_err(Failure::message)?;
    load()?.command(address)
}

/// Start the pinned UGN title normally. Singleplayer and Multiplayer use the
/// provider's authenticated session; no destination or local test mode is added.
pub fn play_command() -> Result<Command, String> {
    load()?.play_command()
}

/// Open the unchanged provider's own account UI in the same isolated profile.
/// Blocking validation only; the caller decides when to spawn this explicit action.
pub fn account_command() -> Result<Command, String> {
    load()?.account_command()
}

fn config_path() -> Result<PathBuf, Failure> {
    if let Some(path) = std::env::var_os(CONFIG_ENV) {
        let path = PathBuf::from(path);
        return absolute_private_path(&path)
            .then_some(path)
            .ok_or(Failure::Configuration);
    }
    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(CONFIG_FILE)));
    sibling
        .filter(|path| path.is_file())
        .or_else(crate::online_setup::config_path)
        .ok_or(Failure::Missing)
}

fn load_checked() -> Result<Provider, Failure> {
    from_path(&config_path()?, PROVIDER_SHA256)
}

fn from_path(path: &Path, approved_hash: &str) -> Result<Provider, Failure> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Failure::Missing);
        }
        _ => {}
    }
    let config = json_file(path, 64 * 1024).map_err(|_| Failure::Configuration)?;
    let provider = Provider {
        config,
        approved_hash: approved_hash.into(),
    };
    provider.validate()?;
    Ok(provider)
}

impl Provider {
    pub fn command(&self, address: &str) -> Result<Command, String> {
        self.command_with_environment(address, std::env::vars_os().map(|(key, _)| key))
            .map_err(Failure::message)
    }

    pub fn account_command(&self) -> Result<Command, String> {
        self.process(false, None, std::env::vars_os().map(|(key, _)| key))
            .map_err(Failure::message)
    }

    pub fn play_command(&self) -> Result<Command, String> {
        self.process(true, None, std::env::vars_os().map(|(key, _)| key))
            .map_err(Failure::message)
    }

    fn command_with_environment(
        &self,
        address: &str,
        inherited: impl IntoIterator<Item = OsString>,
    ) -> Result<Command, Failure> {
        self.process(true, Some(address), inherited)
    }

    fn process(
        &self,
        play: bool,
        address: Option<&str>,
        inherited: impl IntoIterator<Item = OsString>,
    ) -> Result<Command, Failure> {
        if let Some(address) = address {
            validate_address(address)?;
        }
        self.validate()?;
        if let Some(address) = address {
            self.validate_destination(address)?;
        } else if !play {
            self.validate_account_profile()?;
        }
        let config = &self.config;
        let mut command = Command::new(&config.provider);
        command.current_dir(config.provider.parent().ok_or(Failure::Configuration)?);
        // In particular, do not export UGN identity, a copied client ID, a test
        // discovery URL, an inherited session, or an account-free launch mode.
        for key in inherited {
            let upper = key.to_string_lossy().to_ascii_uppercase();
            if upper.starts_with("HORIZON_") || upper.starts_with("UGN_") {
                command.env_remove(key);
            }
        }
        for key in [
            "HORIZON_MSA_CLIENT_ID",
            "HORIZON_MSA_MICROSOFT_ENDPOINT",
            "HORIZON_API_DISCOVERY",
            "HORIZON_SESSION_FILE",
            "HORIZON_ACCOUNT_SESSIONS",
            "HORIZON_LAUNCHER_EXE",
            "HORIZON_LAUNCHER_DEVELOPER_OFFLINE",
            "HORIZON_NO_KEYCHAIN",
            "UGN_WORLDS_ROOT",
            CONFIG_ENV,
        ] {
            command.env_remove(key);
        }
        command
            .env("HORIZON_HOME", &config.game_home)
            .env("HORIZON_LAUNCHER_HOME", &config.launcher_home)
            .env("HORIZON_LAUNCHER_LOCATION_FILE", &config.location_file)
            .env("XDG_DATA_HOME", &config.xdg_data_home)
            .env("XDG_CONFIG_HOME", &config.xdg_config_home)
            .env("XDG_CACHE_HOME", &config.xdg_cache_home)
            .env("HORIZON_LAUNCHER_TRASH", &config.trash)
            .env("HORIZON_LAUNCHER_CLIPBOARD", &config.clipboard)
            .env("HORIZON_LAUNCHER_DESKTOP", &config.desktop)
            .env("HORIZON_LAUNCHER_NO_SELF_UPDATE", "1")
            .env("HORIZON_TELEMETRY_URL", "off")
            .env("HORIZON_NO_HEARTBEAT", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if play {
            command.args([
                "play",
                "--instance",
                &config.instance,
                "--version",
                &config.imported_tag,
            ]);
            if let Some(address) = address {
                command.args(["--server", address]);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW for the provider CLI only.
        }
        Ok(command)
    }

    fn validate(&self) -> Result<(), Failure> {
        let config = &self.config;
        if config.version != 1
            || !sha256_text(&self.approved_hash)
            || !config
                .provider_sha256
                .eq_ignore_ascii_case(&self.approved_hash)
            || !sha256_text(&config.game_sha256)
            || !imported_tag(&config.imported_tag, &config.game_sha256)
            || !component(&config.base_tag)
            || !component(&config.instance)
            || config.instance == crate::instances::DEFAULT
            || !config
                .provider
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case("horizon-launcher.exe"))
        {
            return Err(Failure::Configuration);
        }
        for path in [
            &config.provider,
            &config.launcher_home,
            &config.game_home,
            &config.location_file,
            &config.xdg_data_home,
            &config.xdg_config_home,
            &config.xdg_cache_home,
            &config.trash,
            &config.clipboard,
            &config.desktop,
        ] {
            if !absolute_private_path(path) {
                return Err(Failure::Configuration);
            }
        }
        let launcher = canonical_directory(&config.launcher_home)?;
        let game = canonical_directory(&config.game_home)?;
        let own = [crate::backend::data_dir(), crate::backend::game_home()];
        if overlaps(&launcher, &game)
            || own.iter().any(|home| {
                let home = home.canonicalize().unwrap_or_else(|_| home.clone());
                overlaps(&launcher, &home) || overlaps(&game, &home)
            })
        {
            return Err(Failure::Configuration);
        }
        if file_sha256(&config.provider).map_err(|_| Failure::Provider)?
            != self.approved_hash.to_ascii_lowercase()
        {
            return Err(Failure::Provider);
        }
        self.validate_game()?;
        self.validate_instance()?;
        self.validate_settings()
    }

    fn validate_game(&self) -> Result<(), Failure> {
        #[derive(Deserialize)]
        struct Imported {
            base: String,
            file: String,
            sha256: String,
        }
        let config = &self.config;
        let directory = config
            .launcher_home
            .join("versions")
            .join(&config.imported_tag);
        let record: Imported =
            json_file(&directory.join("imported.json"), 64 * 1024).map_err(|_| Failure::Game)?;
        let lock: serde_json::Value = json_file(&directory.join("research-lock.json"), 1024 * 1024)
            .map_err(|_| Failure::Game)?;
        let minecraft = lock
            .pointer("/minecraft/version")
            .and_then(serde_json::Value::as_str)
            .filter(|version| *version == horizon_platform::version::VANILLA_VERSION)
            .ok_or(Failure::Game)?;
        let resources = directory.join(".local/horizon-client").join(minecraft);
        let manifest: serde_json::Value =
            json_file(&resources.join("horizon-resources.json"), 1024 * 1024)
                .map_err(|_| Failure::Game)?;
        if !regular_file(&directory.join(".installed"))
            || record.base != config.base_tag
            || record.file.is_empty()
            || !record.sha256.eq_ignore_ascii_case(&config.game_sha256)
            || !manifest.is_object()
            || file_sha256(&directory.join("horizon-client.exe")).map_err(|_| Failure::Game)?
                != config.game_sha256.to_ascii_lowercase()
        {
            return Err(Failure::Game);
        }
        Ok(())
    }

    fn validate_instance(&self) -> Result<(), Failure> {
        #[derive(Deserialize)]
        struct Instances {
            instances: BTreeMap<String, crate::instances::Meta>,
        }
        let config = &self.config;
        let store: Instances = json_file(&config.launcher_home.join("instances.json"), 1024 * 1024)
            .map_err(|_| Failure::Instance)?;
        let instance = store
            .instances
            .get(&config.instance)
            .ok_or(Failure::Instance)?;
        let home = config.game_home.join("instances").join(&config.instance);
        if instance.version.as_deref() != Some(config.imported_tag.as_str())
            || instance.java.is_some()
            || !instance.launch.is_empty()
            || !home.is_dir()
        {
            return Err(Failure::Instance);
        }
        for name in ["mods", "horizon-mods", "horizon-native-mods"] {
            if !empty_directory_or_missing(&home.join(name)) {
                return Err(Failure::Instance);
            }
        }
        Ok(())
    }

    fn validate_settings(&self) -> Result<(), Failure> {
        #[derive(Deserialize)]
        struct Settings {
            install_new_versions: bool,
            prune_old_versions: bool,
            #[serde(default)]
            game_args: String,
        }
        let settings: Settings = json_file(
            &self.config.launcher_home.join("settings.json"),
            1024 * 1024,
        )
        .map_err(|_| Failure::Settings)?;
        if settings.install_new_versions
            || settings.prune_old_versions
            || !settings.game_args.trim().is_empty()
        {
            return Err(Failure::Settings);
        }
        Ok(())
    }

    fn validate_destination(&self, address: &str) -> Result<(), Failure> {
        // The unchanged provider treats --server as a saved display name first.
        // An existing alias must not replace the explicitly selected endpoint.
        let home = self
            .config
            .game_home
            .join("instances")
            .join(&self.config.instance);
        let list = crate::server_list::List::load(&home);
        if let Ok((_, entry)) = crate::server_list::find(&list, address) {
            validate_address(&entry.ip).map_err(|_| Failure::Destination)?;
            let requested =
                horizon_platform::servers::parse_address(address).ok_or(Failure::Destination)?;
            let saved =
                horizon_platform::servers::parse_address(&entry.ip).ok_or(Failure::Destination)?;
            if !requested.0.eq_ignore_ascii_case(&saved.0) || requested.1 != saved.1 {
                return Err(Failure::Destination);
            }
        }
        Ok(())
    }

    fn validate_account_profile(&self) -> Result<(), Failure> {
        // Provider GUI startup can automatically reuse an import's resources and
        // execute another installed game's --warm-cache path. Keep this profile
        // exclusively on the pinned UGN import before opening its account UI.
        let versions = self.config.launcher_home.join("versions");
        let metadata = fs::symlink_metadata(&versions).map_err(|_| Failure::AccountProfile)?;
        if !metadata.file_type().is_dir() {
            return Err(Failure::AccountProfile);
        }
        let mut pinned_present = false;
        for entry in fs::read_dir(&versions).map_err(|_| Failure::AccountProfile)? {
            let entry = entry.map_err(|_| Failure::AccountProfile)?;
            let kind = entry.file_type().map_err(|_| Failure::AccountProfile)?;
            if kind.is_symlink() {
                return Err(Failure::AccountProfile);
            }
            if !kind.is_dir() {
                continue;
            }
            // Refuse inaccessible version directories rather than assuming that
            // their installed marker or program is absent.
            for child in fs::read_dir(entry.path()).map_err(|_| Failure::AccountProfile)? {
                child.map_err(|_| Failure::AccountProfile)?;
            }
            let marker = entry.path().join(".installed");
            match fs::symlink_metadata(marker) {
                Ok(marker) if marker.file_type().is_file() => {
                    if entry.file_name().to_str() != Some(self.config.imported_tag.as_str()) {
                        return Err(Failure::AccountProfile);
                    }
                    pinned_present = true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err(Failure::AccountProfile),
            }
        }
        pinned_present.then_some(()).ok_or(Failure::AccountProfile)
    }
}

fn absolute_private_path(path: &Path) -> bool {
    path.is_absolute()
        && path.parent().is_some()
        && !path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
}

fn canonical_directory(path: &Path) -> Result<PathBuf, Failure> {
    if !path.is_dir() {
        return Err(Failure::Configuration);
    }
    path.canonicalize().map_err(|_| Failure::Configuration)
}

fn empty_directory_or_missing(path: &Path) -> bool {
    match fs::read_dir(path) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

fn overlaps(left: &Path, right: &Path) -> bool {
    left.starts_with(right) || right.starts_with(left)
}

fn component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        && !value.contains("..")
}

fn sha256_text(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn imported_tag(tag: &str, digest: &str) -> bool {
    let Some(value) = tag.strip_prefix("imported-") else {
        return false;
    };
    let Some((date, short)) = value.rsplit_once('-') else {
        return false;
    };
    date.len() == 10
        && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
        && short.len() == 7
        && sha256_text(digest)
        && short.eq_ignore_ascii_case(&digest[..7])
}

fn regular_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_file())
}

fn json_file<T: DeserializeOwned>(path: &Path, limit: u64) -> Result<T, ()> {
    if !regular_file(path) {
        return Err(());
    }
    let file = fs::File::open(path).map_err(|_| ())?;
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() as u64 > limit {
        return Err(());
    }
    serde_json::from_slice(&bytes).map_err(|_| ())
}

fn file_sha256(path: &Path) -> Result<String, ()> {
    if !regular_file(path) {
        return Err(());
    }
    let mut file = fs::File::open(path).map_err(|_| ())?;
    if file.metadata().map_err(|_| ())?.len() > 1024 * 1024 * 1024 {
        return Err(());
    }
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| ())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn validate_address(address: &str) -> Result<(), Failure> {
    if address.is_empty() || address.len() > 255 || !address.is_ascii() {
        return Err(Failure::Address);
    }
    if let Some(bracketed) = address.strip_prefix('[') {
        let (host, tail) = bracketed.split_once(']').ok_or(Failure::Address)?;
        host.parse::<std::net::Ipv6Addr>()
            .map_err(|_| Failure::Address)?;
        return if tail.is_empty() {
            Ok(())
        } else {
            validate_port(tail.strip_prefix(':').ok_or(Failure::Address)?)
        };
    }
    if address.matches(':').count() > 1 {
        return Err(Failure::Address);
    }
    let (host, port) = address
        .split_once(':')
        .map_or((address, None), |(h, p)| (h, Some(p)));
    if host.is_empty()
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || !label.as_bytes()[0].is_ascii_alphanumeric()
                || !label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return Err(Failure::Address);
    }
    if let Some(port) = port {
        validate_port(port)?;
    }
    Ok(())
}

fn validate_port(port: &str) -> Result<(), Failure> {
    if port.is_empty()
        || !port.bytes().all(|byte| byte.is_ascii_digit())
        || !port.parse::<u16>().is_ok_and(|port| port > 0)
    {
        return Err(Failure::Address);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::ffi::OsStr;

    struct Fixture {
        root: tempfile::TempDir,
        config: PathBuf,
        json: serde_json::Value,
        provider_hash: String,
    }
    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let directory = root.path();
            let provider = directory.join("programs/horizon-launcher.exe");
            let launcher = directory.join("provider-launcher");
            let game = directory.join("provider-game");
            fs::create_dir_all(provider.parent().unwrap()).unwrap();
            fs::write(&provider, b"MZ synthetic unchanged provider test-only").unwrap();
            let provider_hash = file_sha256(&provider).unwrap();
            let game_bytes = b"MZ synthetic pinned UGN game test-only";
            let game_hash = format!("{:x}", Sha256::digest(game_bytes));
            let tag = format!("imported-2026-12-16-{}", &game_hash[..7]);
            let version = launcher.join("versions").join(&tag);
            let resources = version
                .join(".local/horizon-client")
                .join(horizon_platform::version::VANILLA_VERSION);
            fs::create_dir_all(&resources).unwrap();
            fs::create_dir_all(game.join("instances/ugn-online-test")).unwrap();
            fs::write(version.join("horizon-client.exe"), game_bytes).unwrap();
            fs::write(version.join(".installed"), "").unwrap();
            fs::write(version.join("imported.json"), json!({"base":"nightly-2026-12-13-7ec3f5b","file":"horizon-client.exe","sha256":game_hash}).to_string()).unwrap();
            fs::write(
                version.join("research-lock.json"),
                json!({"minecraft":{"version":horizon_platform::version::VANILLA_VERSION}})
                    .to_string(),
            )
            .unwrap();
            fs::write(resources.join("horizon-resources.json"), "{}").unwrap();
            fs::write(
                launcher.join("instances.json"),
                json!({"instances":{"ugn-online-test":{"name":"UGN online test","version":tag}}})
                    .to_string(),
            )
            .unwrap();
            fs::write(
                launcher.join("settings.json"),
                json!({"install_new_versions":false,"prune_old_versions":false}).to_string(),
            )
            .unwrap();
            // A broken account file must be irrelevant: this module reads no account state.
            fs::write(launcher.join("accounts.json"), "unread account sentinel").unwrap();
            let config = directory.join(CONFIG_FILE);
            let json = json!({
                "version":1,"provider":provider,"provider_sha256":provider_hash,
                "launcher_home":launcher,"game_home":game,"location_file":directory.join("location.json"),
                "xdg_data_home":directory.join("xdg-data"),"xdg_config_home":directory.join("xdg-config"),
                "xdg_cache_home":directory.join("xdg-cache"),"trash":directory.join("trash"),
                "clipboard":directory.join("clipboard"),"desktop":directory.join("desktop"),
                "imported_tag":tag,"instance":"ugn-online-test","game_sha256":game_hash,
                "base_tag":"nightly-2026-12-13-7ec3f5b"
            });
            let fixture = Self {
                root,
                config,
                json,
                provider_hash,
            };
            fixture.save();
            fixture
        }
        fn save(&self) {
            fs::write(&self.config, self.json.to_string()).unwrap();
        }
        fn provider(&self) -> Provider {
            from_path(&self.config, &self.provider_hash).unwrap_or_else(|error| panic!("{error:?}"))
        }
        fn path(&self, key: &str) -> PathBuf {
            PathBuf::from(self.json[key].as_str().unwrap())
        }
        fn version(&self) -> PathBuf {
            self.path("launcher_home")
                .join("versions")
                .join(self.json["imported_tag"].as_str().unwrap())
        }
    }

    #[test]
    fn normal_provider_command_pins_runtime_and_separates_all_ugn_state() {
        let fixture = Fixture::new();
        let provider = fixture.provider();
        let command = provider
            .command_with_environment(
                "play.universalgaming.us",
                [
                    "HORIZON_MSA_CLIENT_ID",
                    "HORIZON_SESSION_FILE",
                    "HORIZON_ACCOUNT_SESSIONS",
                    "HORIZON_TEST_CUSTOM",
                    "UGN_TEST_CUSTOM",
                ]
                .map(OsString::from),
            )
            .unwrap();
        assert_eq!(command.get_program(), fixture.path("provider").as_os_str());
        assert_eq!(command.get_current_dir(), fixture.path("provider").parent());
        let arguments: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            arguments,
            [
                "play",
                "--instance",
                "ugn-online-test",
                "--version",
                fixture.json["imported_tag"].as_str().unwrap(),
                "--server",
                "play.universalgaming.us"
            ]
        );
        for key in [
            "HORIZON_MSA_CLIENT_ID",
            "HORIZON_SESSION_FILE",
            "HORIZON_ACCOUNT_SESSIONS",
            "HORIZON_API_DISCOVERY",
            "HORIZON_LAUNCHER_DEVELOPER_OFFLINE",
            "HORIZON_TEST_CUSTOM",
            "UGN_TEST_CUSTOM",
            "HORIZON_NO_KEYCHAIN",
        ] {
            assert_eq!(
                command.get_envs().find(|(name, _)| *name == key).unwrap().1,
                None
            );
        }
        let value = |key: &str| {
            command
                .get_envs()
                .find(|(name, _)| *name == key)
                .and_then(|(_, value)| value)
        };
        assert_eq!(
            value("HORIZON_HOME"),
            Some(fixture.path("game_home").as_os_str())
        );
        assert_eq!(
            value("HORIZON_LAUNCHER_HOME"),
            Some(fixture.path("launcher_home").as_os_str())
        );
        assert_eq!(
            value("HORIZON_LAUNCHER_NO_SELF_UPDATE"),
            Some(OsStr::new("1"))
        );
        assert!(arguments.iter().all(|arg| !arg.contains("token")
            && !arg.contains("client-id")
            && !arg.contains("developer-single-player")));
        let account = provider.account_command().unwrap();
        assert!(account.get_args().next().is_none());
        assert_eq!(account.get_program(), command.get_program());
        for key in [
            "HORIZON_HOME",
            "HORIZON_LAUNCHER_HOME",
            "HORIZON_LAUNCHER_LOCATION_FILE",
        ] {
            assert_eq!(
                account.get_envs().find(|(name, _)| *name == key).unwrap().1,
                value(key)
            );
        }
    }

    #[test]
    fn title_play_is_authenticated_without_a_server_or_local_preview_mode() {
        let fixture = Fixture::new();
        let provider = fixture.provider();
        let command = provider.play_command().unwrap();
        let arguments: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect();
        assert_eq!(
            arguments,
            [
                "play",
                "--instance",
                "ugn-online-test",
                "--version",
                fixture.json["imported_tag"].as_str().unwrap()
            ]
        );
        assert_eq!(command.get_program(), fixture.path("provider").as_os_str());
        assert!(command
            .get_envs()
            .any(|(name, value)| name == "HORIZON_NO_KEYCHAIN" && value.is_none()));
        // Cached readiness cannot authorize a changed game for title play either.
        fs::write(fixture.version().join("horizon-client.exe"), "changed game").unwrap();
        assert_eq!(provider.play_command().err(), Some(tr(INVALID_GAME).into()));
    }

    #[test]
    fn cached_status_cannot_authorize_changed_provider_or_game_bytes() {
        let fixture = Fixture::new();
        let provider = fixture.provider();
        fs::write(fixture.path("provider"), "changed provider").unwrap();
        assert_eq!(
            provider.command("example.com").err(),
            Some(tr(INVALID_PROVIDER).into())
        );
        assert_eq!(
            provider.account_command().err(),
            Some(tr(INVALID_PROVIDER).into())
        );
        fs::write(
            fixture.path("provider"),
            b"MZ synthetic unchanged provider test-only",
        )
        .unwrap();
        fs::write(fixture.version().join("horizon-client.exe"), "changed game").unwrap();
        assert_eq!(
            provider.command("example.com").err(),
            Some(tr(INVALID_GAME).into())
        );
    }

    #[test]
    fn malformed_configuration_and_unapproved_provider_pins_fail_closed() {
        let mut fixture = Fixture::new();
        assert!(matches!(
            from_path(&fixture.config, PROVIDER_SHA256),
            Err(Failure::Configuration)
        ));
        for (key, value) in [
            ("version", json!(2)),
            ("provider", json!("relative.exe")),
            ("instance", json!("../escape")),
            ("imported_tag", json!("nightly-upstream")),
            ("game_sha256", json!("invalid")),
            ("access_token", json!("synthetic-forbidden-field")),
        ] {
            let original = fixture.json.clone();
            fixture.json[key] = value;
            fixture.save();
            assert!(matches!(
                from_path(&fixture.config, &fixture.provider_hash),
                Err(Failure::Configuration)
            ));
            fixture.json = original;
        }
        fs::write(&fixture.config, "not-json").unwrap();
        assert!(matches!(
            from_path(&fixture.config, &fixture.provider_hash),
            Err(Failure::Configuration)
        ));
        assert!(matches!(
            from_path(
                &fixture.root.path().join("missing.json"),
                &fixture.provider_hash
            ),
            Err(Failure::Missing)
        ));
    }

    #[test]
    fn public_import_record_and_native_instance_must_match_the_pinned_game() {
        let fixture = Fixture::new();
        let record = fixture.version().join("imported.json");
        fs::write(&record,json!({"base":"another-base","file":"horizon-client.exe","sha256":fixture.json["game_sha256"]}).to_string()).unwrap();
        assert!(matches!(
            from_path(&fixture.config, &fixture.provider_hash),
            Err(Failure::Game)
        ));
        fs::write(&record,json!({"base":fixture.json["base_tag"],"file":"horizon-client.exe","sha256":fixture.json["game_sha256"]}).to_string()).unwrap();
        for metadata in [
            json!({"version":"native-other"}),
            json!({"version":fixture.json["imported_tag"],"java":{"minecraft":"26.3"}}),
            json!({"version":fixture.json["imported_tag"],"launch":{"wrapper":"other.exe"}}),
            json!({"version":fixture.json["imported_tag"],"launch":{"env":{"HORIZON_MSA_CLIENT_ID":"synthetic-override"}}}),
        ] {
            fs::write(
                fixture.path("launcher_home").join("instances.json"),
                json!({"instances":{"ugn-online-test":metadata}}).to_string(),
            )
            .unwrap();
            assert!(matches!(
                from_path(&fixture.config, &fixture.provider_hash),
                Err(Failure::Instance)
            ));
        }
    }

    #[test]
    fn added_mods_updates_and_extra_arguments_do_not_enter_the_approved_route() {
        let fixture = Fixture::new();
        let mods = fixture
            .path("game_home")
            .join("instances/ugn-online-test/horizon-native-mods");
        fs::create_dir_all(&mods).unwrap();
        let extra = mods.join("extra.hmod");
        fs::write(&extra, "test-only mod placeholder").unwrap();
        assert!(matches!(
            from_path(&fixture.config, &fixture.provider_hash),
            Err(Failure::Instance)
        ));
        fs::remove_file(extra).unwrap();
        for settings in [
            json!({"install_new_versions":true,"prune_old_versions":false}),
            json!({"install_new_versions":false,"prune_old_versions":true}),
            json!({"install_new_versions":false,"prune_old_versions":false,"game_args":"--server another.example"}),
        ] {
            fs::write(
                fixture.path("launcher_home").join("settings.json"),
                settings.to_string(),
            )
            .unwrap();
            assert!(matches!(
                from_path(&fixture.config, &fixture.provider_hash),
                Err(Failure::Settings)
            ));
        }
    }

    #[test]
    fn addresses_are_plain_hosts_or_ip_endpoints_never_flags_urls_or_shell_text() {
        for valid in [
            "play.universalgaming.us",
            "example.com:25565",
            "127.0.0.1:25565",
            "[::1]",
            "[2001:db8::1]:25565",
        ] {
            assert_eq!(validate_address(valid), Ok(()));
        }
        for invalid in [
            "",
            "--server",
            "https://example.com",
            "example.com;calc",
            "example.com\n--arg",
            "user@example.com",
            "example.com:0",
            "example.com:65536",
            "example.com:",
            "a..example",
            "-bad.example",
            "[example.com]",
            "[::1]evil",
            "::1",
        ] {
            assert_eq!(validate_address(invalid), Err(Failure::Address));
        }
    }

    #[test]
    fn saved_server_names_cannot_redirect_the_explicit_online_destination() {
        let fixture = Fixture::new();
        let provider = fixture.provider();
        let home = fixture.path("game_home").join("instances/ugn-online-test");
        let mut list = crate::server_list::List::load(&home);
        list.add("play.universalgaming.us", "another.example:25565")
            .unwrap();
        list.save(&home).unwrap();
        assert_eq!(
            provider.command("play.universalgaming.us").err(),
            Some(tr(REDIRECTED_ADDRESS).into())
        );
        // The user can still open the provider's own UI to correct its public list.
        assert!(provider.account_command().is_ok());
        list.remove(0).unwrap();
        list.add("UGN Community", "play.universalgaming.us")
            .unwrap();
        list.save(&home).unwrap();
        assert!(provider.command("play.universalgaming.us").is_ok());
        list.remove(0).unwrap();
        list.add("play.universalgaming.us", "PLAY.UNIVERSALGAMING.US:25565")
            .unwrap();
        list.save(&home).unwrap();
        assert!(provider.command("play.universalgaming.us").is_ok());
    }

    #[test]
    fn account_gui_cannot_auto_warm_another_installed_game() {
        let fixture = Fixture::new();
        let provider = fixture.provider();
        let base = fixture
            .path("launcher_home")
            .join("versions/nightly-other-test");
        fs::create_dir(&base).unwrap();
        fs::write(base.join(".installed"), "").unwrap();
        fs::write(
            base.join("horizon-client.exe"),
            "other game must never execute",
        )
        .unwrap();
        assert!(provider.command("play.universalgaming.us").is_ok());
        assert_eq!(
            provider.account_command().err(),
            Some(tr(UNSAFE_ACCOUNT_PROFILE).into())
        );
        fs::remove_file(base.join(".installed")).unwrap();
        fs::remove_file(base.join("horizon-client.exe")).unwrap();
        fs::remove_dir(&base).unwrap();
        assert!(provider.account_command().is_ok());
    }
}
