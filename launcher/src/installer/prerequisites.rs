//! The native preview uses Microsoft's redistributable C/C++ runtime.
//! The main launcher is static, so it can install this prerequisite on a clean PC.
use crate::i18n::tr;
use std::path::Path;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use winreg::RegKey;

const MINIMUM: [u32; 4] = [14, 51, 36247, 0];

fn satisfies(version: Option<[u32; 4]>, files: bool) -> bool {
    files && version.is_some_and(|version| version >= MINIMUM)
}

fn ready() -> bool {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut path = vec![0u16; 32768];
    let length = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) };
    if length == 0 || length as usize >= path.len() {
        return false;
    }
    let system = std::path::PathBuf::from(std::ffi::OsString::from_wide(&path[..length as usize]));
    let files =
        system.join("vcruntime140.dll").is_file() && system.join("vcruntime140_1.dll").is_file();
    [KEY_WOW64_32KEY, KEY_WOW64_64KEY].into_iter().any(|view| {
        let version = (|| {
            let key = RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(
                    r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64",
                    KEY_READ | view,
                )
                .ok()?;
            if key.get_value::<u32, _>("Installed").ok()? != 1 {
                return None;
            }
            Some([
                key.get_value("Major").ok()?,
                key.get_value("Minor").ok()?,
                key.get_value("Bld").ok()?,
                key.get_value("Rbld").ok()?,
            ])
        })();
        satisfies(version, files)
    })
}

/// Called only after the player presses Install, after verified payload staging.
/// An existing adequate runtime causes no child process, prompt or machine change.
pub(super) fn ensure(dir: &Path) -> Result<(), String> {
    if ready() {
        return Ok(());
    }
    let failure = || {
        tr("The Microsoft Visual C++ runtime installation was canceled or failed. Run setup again to finish installing the required Windows runtime.").to_string()
    };
    let program = dir.join("prerequisites/VC_redist.x64.exe");
    if !program.is_file() {
        return Err(failure());
    }
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, WaitForSingleObject, INFINITE,
    };
    let program: Vec<_> = program.as_os_str().encode_wide().chain(Some(0)).collect();
    let verb: Vec<_> = "runas".encode_utf16().chain(Some(0)).collect();
    let parameters: Vec<_> = "/install /passive /norestart"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut execute = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: 1,
        ..Default::default()
    };
    let code = unsafe {
        // Installation runs on a worker; initialise COM for Shell's elevation
        // verb and finish its work synchronously before releasing this thread.
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let launched = ShellExecuteExW(&mut execute);
        if initialized.is_ok() {
            CoUninitialize();
        }
        launched.map_err(|_| failure())?;
        if execute.hProcess.is_invalid() {
            return Err(failure());
        }
        let process = execute.hProcess.0;
        let waited = WaitForSingleObject(process, INFINITE);
        let mut code = 0;
        let read = GetExitCodeProcess(process, &mut code) != 0;
        CloseHandle(process);
        if waited != WAIT_OBJECT_0 || !read {
            return Err(failure());
        }
        code
    };
    if code == 3010 {
        return Err(tr("Microsoft Visual C++ installed successfully. Restart Windows, then run UGN Worlds setup again to finish.").into());
    }
    // 1638 means a newer redistributable is already present. Require its actual
    // x64 installed state and DLLs as well, rather than accepting a code alone.
    if matches!(code, 0 | 1638) && ready() {
        Ok(())
    } else {
        Err(failure())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clean_and_older_windows_require_the_runtime_but_current_and_newer_skip_it() {
        assert!(!super::satisfies(None, false));
        assert!(!super::satisfies(Some([14, 50, 99999, 0]), true));
        assert!(!super::satisfies(Some([14, 51, 36247, 0]), false));
        assert!(super::satisfies(Some([14, 51, 36247, 0]), true));
        assert!(super::satisfies(Some([14, 52, 0, 0]), true));
    }
}
