//! Android's native activity entry into the existing UGN Worlds game.
#![deny(unsafe_op_in_unsafe_fn)]

/// Receives only a one-use session already validated and decrypted by the
/// app-owned prelaunch activity. No credential crosses an Intent or file here.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn Java_com_ugnstudios_worlds_GameActivity_nativeSetOnlineSession(
    mut env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    payload: jni::objects::JByteArray<'_>,
    server: jni::objects::JString<'_>,
) -> jni::sys::jboolean {
    let result = (|| {
        let size = env.get_array_length(&payload).ok()?;
        if !(1..=24 * 1024).contains(&size) {
            return None;
        }
        let target = if server.is_null() {
            None
        } else {
            let size = env
                .call_method(&server, "length", "()I", &[])
                .ok()?
                .i()
                .ok()?;
            if !(1..=255).contains(&size) {
                return None;
            }
            Some(env.get_string(&server).ok()?.to_str().ok()?.to_owned())
        };
        let mut bytes = env.convert_byte_array(&payload).ok()?;
        let accepted = horizon_game::android::stage_online_session(&bytes, target);
        for byte in &mut bytes {
            // SAFETY: each pointer belongs to this live, uniquely borrowed
            // Vec. Volatile stores prevent eliding the transient-buffer wipe.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        Some(accepted)
    })()
    .unwrap_or(false);
    if env.exception_check().unwrap_or(true) {
        let _ = env.exception_clear();
        return jni::sys::JNI_FALSE;
    }
    if result {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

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
    let (okay, kind, message) = match result {
        Ok(Ok(())) => (true, "completed", String::new()),
        Ok(Err(_)) => (
            false,
            "startup_failed",
            "UGN Worlds could not start. Open the launcher to try again.".into(),
        ),
        Err(_) => (
            false,
            "panic",
            "The Android game stopped unexpectedly. Open the launcher to try again.".into(),
        ),
    };
    if let Some(root) = root {
        let report =
            serde_json::json!({"schema": 1, "okay": okay, "kind": kind, "message": message});
        let temporary = root.join("last-game-result.tmp");
        if let Ok(bytes) = serde_json::to_vec(&report)
            && std::fs::write(&temporary, bytes).is_ok()
        {
            let _ = std::fs::rename(temporary, root.join("last-game-result.json"));
        }
    }
    // Returning lets android-activity call ANativeActivity_finish and complete
    // the normal UI-thread lifecycle. GameActivity retires its own :game
    // process only after NativeActivity.onDestroy has finished native cleanup.
    // process::exit here would run global destructors under Android's live
    // RenderThread and let ActivityManager restart a still-visible activity.
}
