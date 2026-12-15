//! Explicit, process-local testing of the bundled UGN preview. This grants no
//! account entitlement and never authorizes preparation or resource downloads.
use crate::{backend, i18n::tr, preview};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

static REQUESTED: AtomicBool = AtomicBool::new(false);

pub const NEED_RESOURCES: &str = "Local preview needs existing prepared game resources. Restore this preview's locally prepared resources from your licensed installation, then try again. Local preview does not download or prepare Minecraft resources.";
pub const UNAVAILABLE: &str = "Local preview requires --local-preview and the bundled UGN preview with valid source provenance. Java instances and other releases are not eligible.";
pub const RESTRICTED_OPTIONS: &str = "Local preview is single-player only and does not use compatibility accounts or download game resources. Remove --account, --join, --server and --allow-jar-downloads.";

/// Called only after parsing the explicit launcher flag. Nothing is persisted or
/// inherited by a later launcher process.
pub fn enable() {
    REQUESTED.store(true, Ordering::Release);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::Acquire)
}

pub fn enabled(tag: &str) -> bool {
    requested() && available(tag)
}

/// Display eligibility only. Merely inspecting the preview, rendering a button,
/// or signing in never opts the player into account-free local testing.
pub fn available(tag: &str) -> bool {
    tag == preview::TAG
        && preview::LOCAL_ONLY
        && preview::root().is_some_and(|root| provenance_in(&root))
}

fn provenance_in(root: &Path) -> bool {
    let Ok(file) = std::fs::File::open(root.join("SOURCE-REVISION.txt")) else {
        return false;
    };
    let mut revision = String::new();
    if file.take(128).read_to_string(&mut revision).is_err() || revision.len() == 128 {
        return false;
    }
    let revision = revision.trim();
    revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Recheck the existing resource-readiness gate on disk, before account lookup,
/// capability probing, preparation or any game-resource download is attempted.
pub fn require_prepared(tag: &str) -> Result<(), String> {
    if !enabled(tag) {
        return Err(tr(UNAVAILABLE).into());
    }
    backend::need_prepared(tag).map_err(|_| tr(NEED_RESOURCES).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn explicit_preview_policy_is_process_local_and_refuses_unprepared_resources() {
        if std::env::var_os("UGN_LOCAL_PREVIEW_TEST_ACTOR").is_some() {
            let root = std::path::PathBuf::from(std::env::var_os("UGN_WORLDS_ROOT").unwrap());
            assert!(available(preview::TAG));
            assert!(!requested());
            assert!(!enabled(preview::TAG));
            enable();
            assert!(requested());
            assert!(enabled(preview::TAG));
            assert!(crate::developer_offline::enabled(preview::TAG));
            for tag in ["developer-local", "v2026.11.10", "nightly-abcdef", "java"] {
                assert!(!available(tag));
                assert!(!enabled(tag));
                assert_eq!(require_prepared(tag), Err(tr(UNAVAILABLE).into()));
            }
            assert_eq!(
                require_prepared(preview::TAG),
                Err(tr(NEED_RESOURCES).into())
            );
            // The fake client cannot execute. Getting this specific error proves
            // that the CLI backend checks resources before a probe or account.
            assert_eq!(
                backend::client_as(preview::TAG, None).unwrap_err(),
                tr(NEED_RESOURCES)
            );
            let mut allowed = Command::new("not-executed");
            allowed.env("HORIZON_SESSION_FILE", "unused-test-session");
            allowed.env("HORIZON_ACCOUNT_SESSIONS", "unused-test-sessions");
            crate::developer_offline::mark(&mut allowed);
            allowed.args(["--world", "LocalPreviewProof", "--creative"]);
            assert!(crate::developer_offline::validate(&allowed).is_ok());
            for key in ["HORIZON_SESSION_FILE", "HORIZON_ACCOUNT_SESSIONS"] {
                assert_eq!(
                    allowed.get_envs().find(|(name, _)| *name == key).unwrap().1,
                    None
                );
            }
            for flag in [
                "--server",
                "--session-file",
                "--session-stdin",
                "--dedicated",
            ] {
                let mut refused = Command::new("not-executed");
                crate::developer_offline::mark(&mut refused);
                refused.arg(flag);
                assert!(crate::developer_offline::validate(&refused).is_err());
            }
            // Missing programs and a path inside the game home must never be
            // inspected, created or granted an EULA by a restricted launch.
            let server_dir = root.join("game/must-not-create-server");
            let notice = tr(crate::developer_offline::NOTICE);
            assert_eq!(
                backend::server_command("missing-program", &server_dir).unwrap_err(),
                notice
            );
            assert_eq!(
                backend::server("missing-program", &server_dir, true).unwrap_err(),
                notice
            );
            for verb in ["start", "restart"] {
                assert_eq!(
                    crate::servers::command(&server_dir, &[verb]).unwrap_err(),
                    notice
                );
                let remote = crate::servers::Entry {
                    name: "Uncontacted fixture".into(),
                    dir: server_dir.clone(),
                    host: Some("unused-fixture.invalid".into()),
                };
                assert_eq!(remote.command(&[verb]).unwrap_err(), notice);
            }
            assert!(!server_dir.exists());
            assert!(!server_dir.join("eula.txt").exists());
            for record in [
                "",
                "invalid",
                &"a".repeat(39),
                &"g".repeat(40),
                &"a".repeat(128),
            ] {
                std::fs::write(root.join("SOURCE-REVISION.txt"), record).unwrap();
                assert!(!available(preview::TAG));
                assert!(!enabled(preview::TAG));
            }
            std::fs::remove_file(root.join("SOURCE-REVISION.txt")).unwrap();
            assert!(!enabled(preview::TAG));
            std::fs::write(
                root.join("SOURCE-REVISION.txt"),
                format!("{}\n", "b".repeat(40)),
            )
            .unwrap();
            assert!(enabled(preview::TAG));
            return;
        }
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("research-lock.json"), "{}").unwrap();
        std::fs::write(
            root.path().join(backend::CLIENT),
            "nonexecutable-test-client",
        )
        .unwrap();
        std::fs::write(root.path().join("SOURCE-REVISION.txt"), "a".repeat(40)).unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                "preview_play::tests::explicit_preview_policy_is_process_local_and_refuses_unprepared_resources",
                "--nocapture",
            ])
            .env("UGN_LOCAL_PREVIEW_TEST_ACTOR", "1")
            .env("UGN_WORLDS_ROOT", root.path())
            .env("HORIZON_LAUNCHER_HOME", root.path().join("launcher"))
            .env("HORIZON_HOME", root.path().join("game"))
            .env_remove(crate::developer_offline::ENV)
            .env("HORIZON_NO_KEYCHAIN", "1");
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            !requested(),
            "the child opt-in must not change this process"
        );
    }
}
