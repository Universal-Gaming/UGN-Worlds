//! Bounded, verified extraction of the public installer appended to this binary.
//! The archive contains public programs only; account setup remains per user.
use crate::i18n::tr;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Command;

const MAGIC: &[u8] = b"UGN-WORLDS-SETUP-V1\0";
const FOOTER: usize = 48 + MAGIC.len();
const MAX_ARCHIVE: u64 = 512 * 1024 * 1024;
const MAX_EXPANDED: u64 = 2 * 1024 * 1024 * 1024;

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 220
        && !name.contains(['\\', ':', '\0'])
        && (name == "UGN-Public-Payload.json" || name.starts_with("payload/"))
        && name.split('/').all(|part| {
            let lower = part.to_ascii_lowercase();
            let stem = lower.split('.').next().unwrap_or("");
            !part.is_empty()
                && !matches!(part, "." | "..")
                && !part.ends_with([' ', '.'])
                && !matches!(
                    lower.as_str(),
                    ".local"
                        | ".git"
                        | "accounts.json"
                        | "secrets.json"
                        | ".secrets"
                        | "saves"
                        | "worlds"
                        | "account-session.lock"
                )
                && !matches!(stem, "con" | "prn" | "aux" | "nul")
                && !(stem.len() == 4
                    && (stem.starts_with("com") || stem.starts_with("lpt"))
                    && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        })
}

fn footer(bytes: &[u8], file_size: u64) -> Result<Option<(u64, u64, [u8; 32])>, String> {
    if bytes.len() != FOOTER || !bytes.ends_with(MAGIC) {
        return Ok(None);
    }
    let offset = u64::from_le_bytes(bytes[..8].try_into().unwrap());
    let size = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
    if offset < 4096
        || size == 0
        || size > MAX_ARCHIVE
        || offset
            .checked_add(size)
            .and_then(|n| n.checked_add(FOOTER as u64))
            != Some(file_size)
    {
        return Err(tr("The Windows installer is incomplete. Download it again.").into());
    }
    Ok(Some((offset, size, bytes[16..48].try_into().unwrap())))
}

fn unpack(data: Vec<u8>, directory: &Path) -> Result<(), String> {
    let invalid = || tr("The Windows installer contains an invalid public payload.").to_string();
    let mut archive = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| invalid())?;
    if archive.len() > 10_000 {
        return Err(invalid());
    }
    let mut expanded = 0u64;
    let mut names = HashSet::new();
    // Validate the entire directory before creating a single payload file.
    for i in 0..archive.len() {
        let item = archive.by_index(i).map_err(|_| invalid())?;
        let name = item.name().map_err(|_| invalid())?;
        if item.is_dir()
            || !safe_name(&name)
            || item
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 != 0 && mode & 0o170000 != 0o100000)
            || !names.insert(name.to_ascii_lowercase())
        {
            return Err(invalid());
        }
        expanded = expanded.checked_add(item.size()).ok_or_else(invalid)?;
        if expanded > MAX_EXPANDED || item.size() > 256 * 1024 * 1024 {
            return Err(invalid());
        }
    }
    if !names.contains("ugn-public-payload.json") || !names.contains("payload/horizon-launcher.exe")
    {
        return Err(invalid());
    }
    for i in 0..archive.len() {
        let mut item = archive.by_index(i).map_err(|_| invalid())?;
        let path = directory.join(item.name().map_err(|_| invalid())?.as_ref());
        fs::create_dir_all(path.parent().ok_or_else(invalid)?).map_err(|_| invalid())?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|_| invalid())?;
        let copied = std::io::copy(&mut item, &mut output).map_err(|_| invalid())?;
        if copied != item.size() {
            return Err(invalid());
        }
        output.flush().map_err(|_| invalid())?;
    }
    Ok(())
}

/// Returns None for the ordinary launcher, or an exit code after the setup child.
pub fn run() -> Result<Option<i32>, String> {
    let invalid = || tr("The Windows installer could not be read. Download it again.").to_string();
    let exe = std::env::current_exe().map_err(|_| invalid())?;
    let mut file = File::open(&exe).map_err(|_| invalid())?;
    let length = file.metadata().map_err(|_| invalid())?.len();
    if length < FOOTER as u64 {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-(FOOTER as i64)))
        .map_err(|_| invalid())?;
    let mut end = vec![0; FOOTER];
    file.read_exact(&mut end).map_err(|_| invalid())?;
    let Some((offset, size, expected)) = footer(&end, length)? else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(offset)).map_err(|_| invalid())?;
    let mut data = Vec::new();
    data.try_reserve_exact(size as usize)
        .map_err(|_| invalid())?;
    (&mut file)
        .take(size)
        .read_to_end(&mut data)
        .map_err(|_| invalid())?;
    let actual: [u8; 32] = Sha256::digest(&data).into();
    if data.len() as u64 != size || actual != expected {
        return Err(tr("The Windows installer checksum failed. Download it again.").into());
    }
    let temporary = tempfile::Builder::new()
        .prefix("UGN-Setup-")
        .tempdir()
        .map_err(|_| invalid())?;
    unpack(data, temporary.path())?;
    let setup = temporary.path().join("horizon-launcher-setup.exe");
    file.seek(SeekFrom::Start(0)).map_err(|_| invalid())?;
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&setup)
        .map_err(|_| invalid())?;
    if std::io::copy(&mut file.take(offset), &mut output).map_err(|_| invalid())? != offset {
        return Err(invalid());
    }
    output.flush().map_err(|_| invalid())?;
    drop(output);
    let status = Command::new(setup)
        .args(std::env::args_os().skip(1))
        .status()
        .map_err(|_| invalid())?;
    Ok(Some(status.code().unwrap_or(1)))
}

pub fn show_error(message: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            window: *mut std::ffi::c_void,
            text: *const u16,
            title: *const u16,
            flags: u32,
        ) -> i32;
    }
    let text: Vec<_> = message.encode_utf16().chain(Some(0)).collect();
    let title: Vec<_> = tr("UGN Worlds Setup")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    #[test]
    fn rejects_escape_links_and_oversized_or_truncated_payloads() {
        for name in [
            "../file",
            "payload/../file",
            "payload/C:/file",
            "payload/a\\b",
            "payload/NUL.txt",
            "payload/.local/token",
            "payload/CON",
            "payload/a.",
        ] {
            assert!(!safe_name(name), "{name}");
        }
        assert!(safe_name(
            "payload/compatibility-provider/horizon-launcher.exe"
        ));
        let mut end = Vec::new();
        end.extend_from_slice(&4096u64.to_le_bytes());
        end.extend_from_slice(&100u64.to_le_bytes());
        end.extend_from_slice(&[0; 32]);
        end.extend_from_slice(MAGIC);
        assert!(footer(&end, 4096 + 100 + FOOTER as u64).unwrap().is_some());
        assert!(footer(&end, 4096 + 99 + FOOTER as u64).is_err());
        end[8..16].copy_from_slice(&(MAX_ARCHIVE + 1).to_le_bytes());
        assert!(footer(&end, 4096 + MAX_ARCHIVE + 1 + FOOTER as u64).is_err());
        let temp = tempfile::tempdir().unwrap();
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        archive
            .start_file("payload/../escape", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"bad").unwrap();
        assert!(unpack(archive.finish().unwrap().into_inner(), temp.path()).is_err());
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}
