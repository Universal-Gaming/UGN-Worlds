//! Windows entrypoint for this account owner's complete, private UGN bundle.
//! Build with rustc and a static CRT; this program has no external dependencies.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{self, Command};

const TEMPLATE: &str = "UGN-Online-Provider.template.json";
const PLACEHOLDER: &str = "\"@BUNDLE_PROVIDER@\"";
const LIMIT: u64 = 64 * 1024;

fn bounded_text(path: &Path, limit: u64) -> Result<String, String> {
    let file = File::open(path).map_err(|_| "A required bundle document could not be opened.")?;
    let mut text = String::new();
    file.take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| "A bundle document is unreadable or is not valid UTF-8.")?;
    if text.len() as u64 > limit {
        return Err("A bundle document exceeds its permitted size.".into());
    }
    Ok(text)
}

fn json_string(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{00}'..='\u{1f}' => {
                use std::fmt::Write;
                write!(out, "\\u{:04x}", character as u32).unwrap();
            }
            _ => out.push(character),
        }
    }
    out.push('"');
    out
}

fn provider_config(template: &str, provider: &str) -> Result<String, String> {
    // Walk complete JSON string tokens: a quoted placeholder within another
    // escaped string must never be mistaken for the provider value.
    let bytes = template.as_bytes();
    let mut cursor = 0;
    let mut replacement = None;
    while cursor < bytes.len() {
        if bytes[cursor] != b'"' {
            cursor += 1;
            continue;
        }
        let start = cursor;
        cursor += 1;
        loop {
            match bytes.get(cursor) {
                Some(b'\\') => cursor += 2,
                Some(b'"') => {
                    cursor += 1;
                    break;
                }
                Some(_) => cursor += 1,
                None => return Err("The bundle provider template has an unfinished string.".into()),
            }
        }
        if &template[start..cursor] == PLACEHOLDER {
            let key = template[..start].trim_end().strip_suffix(':');
            if replacement.is_some()
                || !key.is_some_and(|key| key.trim_end().ends_with("\"provider\""))
            {
                return Err(
                    "The bundle template must have exactly one provider placeholder.".into(),
                );
            }
            replacement = Some((start, cursor));
        }
    }
    let (start, end) =
        replacement.ok_or("The bundle template must have exactly one provider placeholder.")?;
    let mut result = String::with_capacity(template.len() + provider.len());
    result.push_str(&template[..start]);
    result.push_str(&json_string(provider));
    result.push_str(&template[end..]);
    Ok(result)
}

fn preflight(root: &Path) -> Result<String, String> {
    for relative in [
        "launcher/UGN-Worlds-Launcher.exe",
        "UGN-Worlds.exe",
        "research-lock.json",
        "SOURCE-REVISION.txt",
        ".local/horizon-client/26.3/horizon-resources.json",
        "compatibility-provider/horizon-launcher.exe",
    ] {
        if !root.join(relative).is_file() {
            return Err(format!("The complete UGN bundle is missing {relative}. Extract every file into one folder and try again."));
        }
    }
    let revision = bounded_text(&root.join("SOURCE-REVISION.txt"), 128)?;
    let revision = revision.trim();
    if revision.len() != 40 || !revision.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(
            "The bundle source revision is invalid. Restore the complete verified package.".into(),
        );
    }
    let provider = root.join("compatibility-provider/horizon-launcher.exe");
    let provider = provider.to_str().ok_or("This bundle path cannot be represented in JSON. Move it to a folder with a valid Unicode name.")?;
    provider_config(&bounded_text(&root.join(TEMPLATE), LIMIT)?, provider)
}

fn config_path(root: &Path, text: &str) -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .ok_or("Windows LOCALAPPDATA is unavailable.")?;
    let local = PathBuf::from(local);
    if !local.is_absolute() {
        return Err("Windows LOCALAPPDATA must name an absolute folder.".into());
    }
    // FNV-1a separates public metadata for different extraction folders. This is
    // a stable filename key, never an authenticity or security decision.
    let root_text = root
        .to_str()
        .ok_or("The bundle path is not valid Unicode.")?;
    let hash = root_text.bytes().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    let folder = local.join("UGN Worlds/BundleConfig");
    fs::create_dir_all(&folder).map_err(|_| "The bundle metadata folder could not be created.")?;
    let destination = folder.join(format!("{hash:016x}.json"));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "The Windows clock could not be read.")?
        .as_nanos();
    let temporary = folder.join(format!("{hash:016x}.{}.{stamp}.tmp", process::id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)
        .map_err(|_| "The bundle metadata temporary file could not be created.")?;
    let write = || -> std::io::Result<()> {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &destination)
    };
    if write().is_err() {
        let _ = fs::remove_file(&temporary);
        return Err("The bundle provider metadata could not be saved atomically.".into());
    }
    Ok(destination)
}

fn run(arguments: Vec<std::ffi::OsString>) -> Result<i32, String> {
    let exe = std::env::current_exe().map_err(|_| "The bundle location could not be resolved.")?;
    let root = exe.parent().ok_or("The bundle folder is unavailable.")?;
    let text = preflight(root)?;
    let config = config_path(root, &text)?;
    if arguments
        .first()
        .is_some_and(|arg| arg == "--verify-bundle")
    {
        if arguments.len() != 1 {
            return Err("Use --verify-bundle without other arguments.".into());
        }
        return Ok(0);
    }
    let status = Command::new(root.join("launcher/UGN-Worlds-Launcher.exe"))
        .args(arguments)
        .env("UGN_WORLDS_ROOT", root)
        .env("UGN_ONLINE_PROVIDER_CONFIG", config)
        .status()
        .map_err(|_| "The bundled UGN launcher could not be started.")?;
    Ok(status.code().unwrap_or(1))
}

#[cfg(windows)]
fn show_error(message: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut std::ffi::c_void,
            text: *const u16,
            title: *const u16,
            flags: u32,
        ) -> i32;
    }
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "UGN Worlds".encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10);
    }
}

fn main() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let interactive = arguments.is_empty();
    let code = match run(arguments) {
        Ok(code) => code,
        Err(error) => {
            #[cfg(windows)]
            if interactive {
                show_error(&error);
            }
            #[cfg(not(windows))]
            let _ = (interactive, error);
            1
        }
    };
    process::exit(code);
}

#[cfg(test)]
mod tests {
    #[test]
    fn escapes_windows_paths_and_preserves_all_other_metadata() {
        let template =
            "{\"provider\":\"@BUNDLE_PROVIDER@\",\"launcher_home\":\"C:\\\\Keep\\\\profile\"}";
        assert_eq!(super::provider_config(template, "C:\\UGN \"Worlds\"\\日本語\n\\horizon-launcher.exe").unwrap(),
                   "{\"provider\":\"C:\\\\UGN \\\"Worlds\\\"\\\\日本語\\u000a\\\\horizon-launcher.exe\",\"launcher_home\":\"C:\\\\Keep\\\\profile\"}");
    }

    #[test]
    fn requires_exactly_one_complete_provider_value() {
        for invalid in [
            "{}",
            "{\"other\":\"@BUNDLE_PROVIDER@\"}",
            "{\"provider\":\"@BUNDLE_PROVIDER@\",\"provider\":\"@BUNDLE_PROVIDER@\"}",
            "{\"provider\":\"unfinished",
            "{\"provider\":\"embedded \\\"@BUNDLE_PROVIDER@\\\"\"}",
        ] {
            assert!(super::provider_config(invalid, "C:\\provider.exe").is_err());
        }
    }
}
