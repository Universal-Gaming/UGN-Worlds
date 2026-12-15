//! UGN's own complete Windows installer updates. The inherited Horizon updater
//! stays disabled: a successful check only offers a validated browser download.
//! No update is downloaded, executed or installed without the player's action.
use crate::i18n::tr;
use serde::Deserialize;
use std::io::Read;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("UGN_WORLDS_VERSION");
pub const METADATA_URL: &str =
    "https://universal-gaming.github.io/UGN-Launcher/downloads/windows.json";

const REPOSITORY: &str = "https://github.com/Universal-Gaming/UGN-Launcher";
const SOURCE_REPOSITORY: &str = "https://github.com/Universal-Gaming/UGN-Worlds";
const INSTALLER_FILENAME: &str = "UGN-Worlds-Setup-Windows-x64.exe";
const MAX_METADATA_BYTES: usize = 16 * 1024;
const MAX_INSTALLER_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const NETWORK_ERROR: &str = "Could not check for UGN Worlds updates. Check your connection and try again. You can continue using this launcher.";
const METADATA_ERROR: &str = "The UGN Worlds update information is invalid or unsupported. Try again later. You can continue using this launcher.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    /// The installed version is equal to or newer than the published version.
    UpToDate,
    Available(Release),
}

/// Constructed only after the complete public release metadata is validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    version: String,
    download_url: String,
    release_url: String,
    sha256: String,
    bytes: u64,
}

impl Release {
    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn download_url(&self) -> &str {
        &self.download_url
    }

    pub fn release_url(&self) -> &str {
        &self.release_url
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

/// Blocking public HTTPS request. Call on a worker so startup/gameplay continue
/// during offline connections, service errors and canceled or slow requests.
pub fn check() -> Result<UpdateStatus, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .redirects(0)
        .build();
    check_using(CURRENT_VERSION, || {
        let response = agent
            .get(METADATA_URL)
            .set("Accept", "application/json")
            .set("Cache-Control", "no-cache, no-store, max-age=0")
            .set("Pragma", "no-cache")
            .set(
                "User-Agent",
                &format!("UGN-Worlds-Launcher/{CURRENT_VERSION}"),
            )
            .call()
            .map_err(|_| CheckError::Network)?;
        // A redirection is never followed and its body is never treated as
        // metadata. The canonical HTTPS Pages endpoint is the only source.
        if response.status() != 200 {
            return Err(CheckError::Network);
        }
        if response.header("Content-Length").is_some_and(|size| {
            size.parse::<u64>()
                .map_or(true, |n| n > MAX_METADATA_BYTES as u64)
        }) {
            return Err(CheckError::Metadata);
        }
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(MAX_METADATA_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| CheckError::Network)?;
        Ok(bytes)
    })
    .map_err(CheckError::message)
}

/// Pure validation for callers that already have the public release document.
/// The same strict checks apply as to a startup HTTPS response.
pub fn check_metadata(bytes: &[u8]) -> Result<UpdateStatus, String> {
    classify(CURRENT_VERSION, bytes).map_err(CheckError::message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckError {
    Network,
    Metadata,
}

impl CheckError {
    fn message(self) -> String {
        tr(match self {
            Self::Network => NETWORK_ERROR,
            Self::Metadata => METADATA_ERROR,
        })
        .into()
    }
}

fn check_using(
    current: &str,
    fetch: impl FnOnce() -> Result<Vec<u8>, CheckError>,
) -> Result<UpdateStatus, CheckError> {
    let bytes = fetch()?;
    classify(current, &bytes)
}

fn classify(current: &str, bytes: &[u8]) -> Result<UpdateStatus, CheckError> {
    let release = validate(bytes)?;
    let installed = version(current).ok_or(CheckError::Metadata)?;
    let available = version(&release.version).ok_or(CheckError::Metadata)?;
    Ok(if available > installed {
        UpdateStatus::Available(release)
    } else {
        UpdateStatus::UpToDate
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    // Preview 3 shipped before explicit schema versioning. An absent field is
    // the same v1 contract; a future different schema must be handled explicitly.
    #[serde(default = "schema_one")]
    schema_version: u32,
    version: String,
    platform: String,
    filename: String,
    download_url: String,
    release_url: String,
    sha256: String,
    bytes: u64,
    source_revision: String,
    source_url: String,
    source_download_url: String,
    // Public preview packaging state, not an authentication or integrity claim.
    unsigned: bool,
}

fn schema_one() -> u32 {
    1
}

fn version(value: &str) -> Option<semver::Version> {
    let parsed = semver::Version::parse(value).ok()?;
    if value.len() > 64 || !parsed.build.is_empty() || parsed.to_string() != value {
        return None;
    }
    // This distribution has stable and numbered preview releases. Other labels
    // must not accidentally move an installed launcher onto a different channel.
    if !parsed.pre.is_empty() {
        let number = parsed.pre.as_str().strip_prefix("preview.")?;
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        number.parse::<u32>().ok()?;
    }
    Some(parsed)
}

fn hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && value.bytes().any(|byte| byte != b'0')
}

fn release_tag(value: &str, release_version: &semver::Version) -> Option<String> {
    let tag = value.strip_prefix(&format!("{REPOSITORY}/releases/tag/"))?;
    // Exact URL construction below excludes credentials, custom ports, queries,
    // fragments, encoded path separators, extra path components and other hosts.
    if tag.len() > 100
        || !tag
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
    {
        return None;
    }
    if tag == format!("ugn-worlds-v{release_version}") {
        return Some(tag.into());
    }
    // The first previews used a date-based tag. Retain that documented format
    // for the 0.1.0 series and require its preview number to match the version.
    if (
        release_version.major,
        release_version.minor,
        release_version.patch,
    ) != (0, 1, 0)
    {
        return None;
    }
    let number = release_version.pre.as_str().strip_prefix("preview.")?;
    let date = tag.strip_prefix(&format!("ugn-worlds-preview-{number}-"))?;
    if date.len() != 8 || !date.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    chrono::NaiveDate::parse_from_str(date, "%Y%m%d").ok()?;
    Some(tag.into())
}

fn validate(bytes: &[u8]) -> Result<Release, CheckError> {
    if bytes.is_empty() || bytes.len() > MAX_METADATA_BYTES {
        return Err(CheckError::Metadata);
    }
    let metadata: Metadata = serde_json::from_slice(bytes).map_err(|_| CheckError::Metadata)?;
    let release_version = version(&metadata.version).ok_or(CheckError::Metadata)?;
    let tag = release_tag(&metadata.release_url, &release_version).ok_or(CheckError::Metadata)?;
    let downloads = format!("{REPOSITORY}/releases/download/{tag}");
    if metadata.schema_version != 1
        || metadata.platform != "windows-x64"
        || metadata.filename != INSTALLER_FILENAME
        || metadata.download_url != format!("{downloads}/{INSTALLER_FILENAME}")
        || !hex(&metadata.sha256, 64)
        || !(1..=MAX_INSTALLER_BYTES).contains(&metadata.bytes)
        || !hex(&metadata.source_revision, 40)
        || metadata.source_url != format!("{SOURCE_REPOSITORY}/tree/{}", metadata.source_revision)
        || metadata.source_download_url
            != format!(
                "{downloads}/UGN-Worlds-Source-{}.zip",
                &metadata.source_revision[..10]
            )
    {
        return Err(CheckError::Metadata);
    }
    // The checksum and unsigned flag are public release information. Merely
    // reading them must never claim a download has been verified or executed.
    let _ = metadata.unsigned;
    Ok(Release {
        version: metadata.version,
        download_url: metadata.download_url,
        release_url: metadata.release_url,
        sha256: metadata.sha256,
        bytes: metadata.bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn manifest(version: &str, tag: &str) -> Value {
        json!({
            "schema_version": 1,
            "version": version,
            "platform": "windows-x64",
            "filename": "UGN-Worlds-Setup-Windows-x64.exe",
            "download_url": format!("https://github.com/Universal-Gaming/UGN-Launcher/releases/download/{tag}/UGN-Worlds-Setup-Windows-x64.exe"),
            "release_url": format!("https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/{tag}"),
            "sha256": "08fa7f4ea995adb8b062b0cf1d444c91ad2e90cf727cf37e5c9c64bb2dff7b1f",
            "bytes": 328958759,
            "source_revision": "4a81cd698ff475186f13dabb8084fc5839ec8035",
            "source_url": "https://github.com/Universal-Gaming/UGN-Worlds/tree/4a81cd698ff475186f13dabb8084fc5839ec8035",
            "source_download_url": format!("https://github.com/Universal-Gaming/UGN-Launcher/releases/download/{tag}/UGN-Worlds-Source-4a81cd698f.zip"),
            "unsigned": true
        })
    }

    fn check_manifest(current: &str, value: &Value) -> Result<UpdateStatus, CheckError> {
        check_using(current, || Ok(serde_json::to_vec(value).unwrap()))
    }

    #[test]
    fn numbered_preview_and_stable_updates_are_compared_without_downgrades() {
        let preview = manifest("0.1.0-preview.10", "ugn-worlds-preview-10-20261215");
        let UpdateStatus::Available(release) = check_manifest("0.1.0-preview.4", &preview).unwrap()
        else {
            panic!("a later numbered preview must be offered");
        };
        assert_eq!(release.version(), "0.1.0-preview.10");
        assert_eq!(release.bytes(), 328958759);
        assert_eq!(
            check_manifest("0.1.0-preview.10", &preview),
            Ok(UpdateStatus::UpToDate)
        );
        assert_eq!(
            check_manifest("0.1.0-preview.11", &preview),
            Ok(UpdateStatus::UpToDate)
        );
        let stable = manifest("0.1.0", "ugn-worlds-v0.1.0");
        assert!(matches!(
            check_manifest("0.1.0-preview.10", &stable),
            Ok(UpdateStatus::Available(_))
        ));
        assert_eq!(
            check_manifest("0.1.0", &preview),
            Ok(UpdateStatus::UpToDate)
        );
        let later = manifest("0.2.0", "ugn-worlds-v0.2.0");
        assert!(matches!(
            check_manifest("0.1.0", &later),
            Ok(UpdateStatus::Available(_))
        ));
    }

    #[test]
    fn legacy_metadata_is_supported_and_unknown_schemas_are_refused() {
        let mut value = manifest("0.1.0-preview.3", "ugn-worlds-preview-3-20261215");
        value.as_object_mut().unwrap().remove("schema_version");
        assert_eq!(
            check_manifest(CURRENT_VERSION, &value),
            Ok(UpdateStatus::UpToDate)
        );
        value["schema_version"] = json!(2);
        assert_eq!(
            check_manifest(CURRENT_VERSION, &value),
            Err(CheckError::Metadata)
        );
        value["schema_version"] = json!(1);
        value["execute"] = json!("arbitrary.exe");
        assert_eq!(
            check_manifest(CURRENT_VERSION, &value),
            Err(CheckError::Metadata)
        );
    }

    #[test]
    fn only_canonical_ugn_release_and_source_urls_can_be_offered() {
        let good = manifest("0.1.0-preview.5", "ugn-worlds-preview-5-20261215");
        for field in [
            "download_url",
            "release_url",
            "source_url",
            "source_download_url",
        ] {
            for replaced in [
                "http://github.com/Universal-Gaming/UGN-Launcher/releases/download/x/file.exe",
                "https://github.com.evil.invalid/Universal-Gaming/UGN-Launcher/releases/download/x/file.exe",
                "https://user:password@github.com/Universal-Gaming/UGN-Launcher/releases/download/x/file.exe",
                "file:///C:/temp/payload.exe",
                "https://github.com:443/Universal-Gaming/UGN-Launcher/releases/download/x/file.exe",
            ] {
                let mut value = good.clone();
                value[field] = json!(replaced);
                assert_eq!(check_manifest(CURRENT_VERSION, &value), Err(CheckError::Metadata));
            }
            for suffix in ["?download=1", "#fragment", "/../evil", "%2f..%2f"] {
                let mut value = good.clone();
                value[field] = json!(format!("{}{suffix}", good[field].as_str().unwrap()));
                assert_eq!(
                    check_manifest(CURRENT_VERSION, &value),
                    Err(CheckError::Metadata)
                );
            }
        }
        let mut different_tag = good.clone();
        different_tag["release_url"] = json!("https://github.com/Universal-Gaming/UGN-Launcher/releases/tag/ugn-worlds-preview-6-20261215");
        assert_eq!(
            check_manifest(CURRENT_VERSION, &different_tag),
            Err(CheckError::Metadata)
        );
        let invalid_date = manifest("0.1.0-preview.5", "ugn-worlds-preview-5-20261345");
        assert_eq!(
            check_manifest(CURRENT_VERSION, &invalid_date),
            Err(CheckError::Metadata)
        );
    }

    #[test]
    fn damaged_metadata_never_becomes_an_update_offer() {
        let good = manifest("0.1.0-preview.5", "ugn-worlds-preview-5-20261215");
        for (key, bad) in [
            ("version", json!("v0.1.0-preview.5")),
            ("version", json!("0.1.0-preview.05")),
            ("version", json!("0.1.0-preview.5+injected")),
            ("version", json!("0.1.0-beta.5")),
            ("platform", json!("android-arm64")),
            ("filename", json!("horizon-launcher.exe")),
            ("sha256", json!("00")),
            ("sha256", json!("0".repeat(64))),
            ("bytes", json!(0)),
            ("bytes", json!(8_u64 * 1024 * 1024 * 1024 + 1)),
            ("source_revision", json!("4a81")),
            ("source_revision", json!("0".repeat(40))),
        ] {
            let mut value = good.clone();
            value[key] = bad;
            assert_eq!(
                check_manifest(CURRENT_VERSION, &value),
                Err(CheckError::Metadata)
            );
        }
        for bytes in [
            Vec::new(),
            b"<html>Service unavailable</html>".to_vec(),
            vec![b' '; MAX_METADATA_BYTES + 1],
        ] {
            assert_eq!(
                check_using(CURRENT_VERSION, || Ok(bytes)),
                Err(CheckError::Metadata)
            );
        }
    }

    #[test]
    fn network_failures_remain_recoverable_without_an_update_offer() {
        assert_eq!(
            check_using(CURRENT_VERSION, || Err(CheckError::Network)),
            Err(CheckError::Network)
        );
        let later = manifest("0.1.0-preview.5", "ugn-worlds-preview-5-20261215");
        assert!(matches!(
            check_manifest(CURRENT_VERSION, &later),
            Ok(UpdateStatus::Available(_))
        ));
    }
}
