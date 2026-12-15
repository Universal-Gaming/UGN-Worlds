//! The UGN preview uses the client built with this fork, never an upstream download.
use std::path::{Path, PathBuf};

pub const TAG: &str = "v0.1.0-preview.1";
/// No runtime setting can enable inherited upstream distribution or update downloads.
pub const LOCAL_ONLY: bool = true;
/// The inherited launcher-only installer cannot install the complete portable UGN runtime.
pub const INSTALLER_AVAILABLE: bool = false;

/// A portable release keeps its lock and executables beside the launcher. A checkout
/// may instead use its own target/fast or target/release build. An explicit root is
/// useful for development and for installations on another drive.
pub fn root() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("UGN_WORLDS_ROOT").filter(|p| !p.is_empty()) {
        return usable_root(Path::new(&root));
    }
    let exe = std::env::current_exe().ok()?;
    for parent in exe.ancestors().skip(1).take(6) {
        if let Some(root) = usable_root(parent) {
            return Some(root);
        }
    }
    None
}

fn usable_root(path: &Path) -> Option<PathBuf> {
    // Commands run from the game's data folder, so a relative override must be resolved
    // before either the executable or its resource paths are handed to a child process.
    let path = crate::backend::plain(path.canonicalize().ok()?);
    (path.join("research-lock.json").is_file() && client_in(&path).is_some()).then_some(path)
}

pub fn client_in(root: &Path) -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "horizon-client.exe"
    } else {
        "horizon-client"
    };
    let branded = if cfg!(windows) {
        "UGN-Worlds.exe"
    } else {
        "ugn-worlds"
    };
    [
        root.join(branded),
        root.join(name),
        root.join("target/fast").join(name),
        root.join("target/release").join(name),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

pub fn releases() -> Vec<crate::backend::Release> {
    vec![crate::backend::Release {
        tag: TAG.into(),
        name: crate::i18n::tr("UGN Worlds - Preview 1").into(),
        body: crate::i18n::tr("UGN Studios development preview. Uses the client supplied with this build. Minecraft Java Edition ownership and prepared resources are required. Based on Horizon; upstream and third-party licenses remain included.").into(),
        date: String::new(),
        time: String::new(),
        // A local sentinel lets the existing version picker recommend this release;
        // backend::install handles it without invoking any network download.
        asset: Some(("local:ugn-worlds-preview-1".into(), 0)),
        prerelease: true,
        nightly: None,
    }]
}

pub fn missing_build() -> String {
    crate::i18n::tr("The UGN Worlds client is missing. Extract the complete Preview 1 package, or build horizon-game in this checkout. The launcher needs research-lock.json and the client together. It will not replace this fork with an upstream download.").into()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    #[test]
    fn local_build_requires_the_lock_and_a_client() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("research-lock.json"), "{}").unwrap();
        assert!(super::usable_root(dir.path()).is_none());
        let client = if cfg!(windows) {
            "UGN-Worlds.exe"
        } else {
            "ugn-worlds"
        };
        std::fs::write(dir.path().join(client), "local-client").unwrap();
        assert_eq!(
            super::usable_root(dir.path()),
            Some(crate::backend::plain(dir.path().canonicalize().unwrap()))
        );
        assert_eq!(super::client_in(dir.path()), Some(dir.path().join(client)));
    }
    #[test]
    fn packaged_client_takes_priority_over_an_internal_or_checkout_binary() {
        let dir = tempfile::tempdir().unwrap();
        let internal = if cfg!(windows) {
            "horizon-client.exe"
        } else {
            "horizon-client"
        };
        let branded = if cfg!(windows) {
            "UGN-Worlds.exe"
        } else {
            "ugn-worlds"
        };
        std::fs::create_dir_all(dir.path().join("target/fast")).unwrap();
        std::fs::write(dir.path().join("target/fast").join(internal), "checkout").unwrap();
        assert_eq!(
            super::client_in(dir.path()),
            Some(dir.path().join("target/fast").join(internal))
        );
        std::fs::write(dir.path().join(internal), "internal").unwrap();
        std::fs::write(dir.path().join(branded), "packaged").unwrap();
        assert_eq!(super::client_in(dir.path()), Some(dir.path().join(branded)));
    }

    #[test]
    fn an_upstream_release_is_refused_without_starting_a_download() {
        let mut release = super::releases().remove(0);
        release.tag = "v0.2.97".into();
        release.asset = Some(("https://example.invalid/upstream.zip".into(), 123));
        let progressed = std::cell::Cell::new(false);
        let refused = crate::backend::install(&release, |_| progressed.set(true));
        assert!(refused.is_err());
        assert!(!progressed.get());
    }
    #[test]
    fn a_relative_build_root_becomes_absolute_before_launch() {
        // Keep the process cwd untouched: unrelated launcher tests may run concurrently.
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let relative = PathBuf::from(dir.path().file_name().unwrap());
        std::fs::write(dir.path().join("research-lock.json"), "{}").unwrap();
        let client = if cfg!(windows) {
            "UGN-Worlds.exe"
        } else {
            "ugn-worlds"
        };
        std::fs::write(dir.path().join(client), "local-client").unwrap();
        let resolved = super::usable_root(&relative).unwrap();
        assert!(resolved.is_absolute());
        assert_eq!(super::client_in(&resolved), Some(resolved.join(client)));
    }
    #[cfg(windows)]
    #[test]
    fn checkout_runtime_stages_only_the_game_and_runtime_payload() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("checkout");
        let build = source.join("target/fast");
        let slot = dir.path().join("runtime-slot");
        std::fs::create_dir_all(build.join("deps")).unwrap();
        std::fs::create_dir_all(build.join("native-data/test")).unwrap();
        std::fs::create_dir_all(source.join(".git")).unwrap();
        std::fs::write(source.join("research-lock.json"), "{}").unwrap();
        std::fs::write(build.join("horizon-client.exe"), "compiled-client").unwrap();
        std::fs::write(build.join("runtime.dll"), "dependency").unwrap();
        std::fs::write(build.join("native-data/test/table"), "data").unwrap();
        std::fs::write(build.join("native-mods.json"), "{}").unwrap();
        std::fs::write(build.join("horizon-wasm-std.wasm"), "wasm-runtime").unwrap();
        std::fs::write(build.join("deps/private-build-output"), "not-runtime").unwrap();
        std::fs::write(source.join(".git/config"), "not-runtime").unwrap();
        let guard = crate::windows_runtime::stage(&source, &slot).unwrap();
        let staged = slot.join("game");
        assert_eq!(
            std::fs::read(staged.join("horizon-client.exe")).unwrap(),
            b"compiled-client"
        );
        assert!(staged.join("runtime.dll").is_file());
        assert!(staged.join("native-data/test/table").is_file());
        assert!(staged.join("native-mods.json").is_file());
        assert!(staged.join("horizon-wasm-std.wasm").is_file());
        assert!(!staged.join("deps").exists());
        assert!(!staged.join(".git").exists());
        assert!(!staged.join("target").exists());
        assert_eq!(
            std::fs::metadata(staged.join(".installed")).unwrap().len(),
            0
        );
        drop(guard);
    }
    #[cfg(windows)]
    #[test]
    fn launcher_only_setup_is_refused_before_writing_an_installation() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("not-created");
        let options = crate::installer::Options {
            dir: destination.clone(),
            desktop: false,
            remove_data: false,
        };
        let progressed = std::cell::Cell::new(false);
        assert!(crate::installer::install(&options, |_, _| progressed.set(true)).is_err());
        assert!(!destination.exists());
        assert!(!progressed.get());
    }
}
