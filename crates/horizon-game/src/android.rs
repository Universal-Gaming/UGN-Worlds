//! Android's real native app entry into the existing UGN game.
pub use horizon_client::android::AndroidApp;

pub fn request_back() {
    horizon_client::android::request_back();
}

pub fn stage_online_session(bytes: &[u8], server: Option<String>) -> bool {
    horizon_client::android::stage_online_session(bytes, server)
}

/// Runs the selected mode in its private game activity process. Online mode
/// requires the launcher's fresh verified in-memory session. Explicit local
/// preview retains the existing developer-single-player network restriction.
/// Resource discovery never grants ownership.
pub fn run(app: AndroidApp) -> Result<(), String> {
    let root = app
        .internal_data_path()
        .ok_or("Android app storage is unavailable")?;
    let root = root
        .canonicalize()
        .map_err(|_| "Android app storage is unavailable")?;
    let resources = root.join("resources/26.3");
    let resources = resources
        .canonicalize()
        .map_err(|_| "Import your compatible game resources before playing")?;
    if !resources.starts_with(&root) || !resources.join("horizon-resources.json").is_file() {
        return Err("The imported game resources are unavailable".into());
    }
    let game = root.join("game");
    let home = root.join("home");
    for folder in [&game, &home] {
        std::fs::create_dir_all(folder).map_err(|_| "Android app storage is unavailable")?;
        if !folder
            .canonicalize()
            .map_err(|_| "Android app storage is unavailable")?
            .starts_with(&root)
        {
            return Err("Android game folders must stay in app storage".into());
        }
    }
    let mode = horizon_client::android::configure_launch(&root)?;
    let (local_preview, server) = match mode {
        horizon_client::android::LaunchMode::LocalPreview => (true, None),
        horizon_client::android::LaunchMode::Online { server } => (false, server),
    };
    horizon_client::android::initialize(app)?;
    horizon_guest_stack::check_current().map_err(str::to_owned)?;
    super::set_icon_png(horizon_theme::ICON_PNG);
    super::give_menu_look();
    let startup = horizon_client::entry::prepare_android_launch(
        &root,
        &resources,
        &game,
        &home,
        local_preview,
        server.as_deref(),
    )
    .map_err(|error| error.to_string())?;
    horizon_mod_host::main_with(Vec::new(), &[], &[], startup).map_err(|error| error.to_string())
}
