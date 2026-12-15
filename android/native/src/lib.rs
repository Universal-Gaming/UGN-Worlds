//! Android's native activity entry into the existing UGN Worlds game.
#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_GameActivity_nativeBack(
    _: *mut std::ffi::c_void,
    _: *mut std::ffi::c_void,
) {
    horizon_game::android::request_back();
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: horizon_game::android::AndroidApp) {
    let root = app.internal_data_path();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        horizon_game::android::run(app)
    }));
    let (okay, message) = match result {
        Ok(Ok(())) => (true, String::new()),
        Ok(Err(error)) => (false, error),
        Err(_) => (
            false,
            "The Android game stopped unexpectedly. Open the launcher to try again.".into(),
        ),
    };
    if let Some(root) = root {
        let report = serde_json::json!({"schema": 1, "okay": okay, "message": message});
        let temporary = root.join("last-game-result.tmp");
        if let Ok(bytes) = serde_json::to_vec(&report)
            && std::fs::write(&temporary, bytes).is_ok()
        {
            let _ = std::fs::rename(temporary, root.join("last-game-result.json"));
        }
    }
    // The activity runs in :game, separate from the launcher. Every game start
    // needs fresh engine hooks and a fresh winit event loop; neither can restart
    // in an Android process whose old activity has been destroyed.
    std::process::exit(i32::from(!okay));
}
