//! Embeds Horizon's icon (`packaging/icons/horizon.ico`) in the Windows executables, as icon
//! resource 1: Explorer and the task bar show it, and the window takes it as its icon.
fn main() {
    let version_file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../packaging/ugn-worlds-version.txt"
    );
    println!("cargo:rerun-if-changed={version_file}");
    let version = std::fs::read_to_string(version_file).expect("UGN release version");
    let version = version.trim();
    let (components, preview) = release_components(version)
        .expect("UGN release version must be X.Y.Z or X.Y.Z-preview.N with canonical u16 numbers");
    #[cfg(not(windows))]
    let _ = (components, preview);
    println!("cargo:rustc-env=UGN_WORLDS_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        // Resolve imports before main from System32, never a nearby injector DLL (#13108).
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        // Unoptimised builds overflow Windows' default 1 MiB main-thread stack while the window
        // builds its first frame (0xC00000FD at start); release builds keep the default.
        if std::env::var("PROFILE").as_deref() == Ok("debug") {
            println!("cargo:rustc-link-arg-bins=/STACK:16777216");
        }
    }
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    let ico = format!("{dir}/../packaging/icons/ugn-worlds.ico");
    println!("cargo:rerun-if-changed={ico}");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(&ico);
        resource.set("ProductName", "UGN Worlds Launcher");
        let description = preview.map_or_else(
            || "UGN Worlds Launcher".to_string(),
            |number| format!("UGN Worlds Launcher - Preview {number}"),
        );
        resource.set("FileDescription", &description);
        resource.set("CompanyName", "UGN Studios");
        resource.set("ProductVersion", version);
        resource.set(
            "FileVersion",
            &format!(
                "{}.{}.{}.{}",
                components[0],
                components[1],
                components[2],
                preview.unwrap_or(0)
            ),
        );
        resource.set(
            "LegalCopyright",
            "UGN Studios; Horizon contributors. LGPL-3.0-or-later",
        );
        if let Err(e) = resource.compile() {
            panic!("embedding {ico}: {e}");
        }
    }
}

fn release_components(version: &str) -> Option<([u16; 3], Option<u16>)> {
    let number = |part: &str| {
        part.parse::<u16>()
            .ok()
            .filter(|value| value.to_string() == part)
    };
    let (base, preview) = match version.split_once("-preview.") {
        Some((base, preview)) => (base, Some(number(preview)?)),
        None => (version, None),
    };
    let mut parts = base.split('.');
    let components = [
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    ];
    parts.next().is_none().then_some((components, preview))
}
