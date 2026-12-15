//! Android's generated command line, shared with the real Options parser tests.
use horizon_mod_package::selection::LaunchArguments;
use std::path::Path;

pub(crate) fn launch(
    root: &Path,
    resources: &Path,
    game: &Path,
    home: &Path,
    local_preview: bool,
    server: Option<&str>,
) -> crate::Result<LaunchArguments> {
    let mut args = vec![
        "--resources".into(),
        resources.to_string_lossy().into_owned(),
        "--game-dir".into(),
        game.to_string_lossy().into_owned(),
        "--home".into(),
        home.to_string_lossy().into_owned(),
        "--render-distance".into(),
        "4".into(),
        "--fullscreen".into(),
    ];
    if local_preview {
        args.push("--developer-single-player".into());
    }
    if let Some(server) = server {
        args.extend(["--quickPlayMultiplayer".into(), server.into()]);
    }
    Ok(LaunchArguments::parse(args.into_iter(), root, home, None)?)
}
