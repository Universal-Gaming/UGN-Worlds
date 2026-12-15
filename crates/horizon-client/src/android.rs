//! Native activity state for the existing game's winit startup paths.
use horizon_client_render::{android_runtime, touch};
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use winit::event_loop::EventLoop;
use winit::platform::android::EventLoopBuilderExtAndroid;
static BACK_REQUESTED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static PENDING_SESSION: Mutex<Option<PendingSession>> = Mutex::new(None);

struct PendingSession {
    session: crate::auth::AuthSession,
    server: Option<String>,
    at: Instant,
}

pub enum LaunchMode {
    LocalPreview,
    Online { server: Option<String> },
}

/// Java calls this only after its Keystore-protected one-use ticket has been
/// validated. Parsing does not establish ownership: the launcher must complete
/// the real Minecraft Services ownership/profile checks before making a ticket.
pub fn stage_online_session(bytes: &[u8], server: Option<String>) -> bool {
    if STARTED.load(Ordering::Acquire) || bytes.is_empty() || bytes.len() > 24 * 1024 {
        return false;
    }
    if server.as_deref().is_some_and(|value| !valid_server(value)) {
        return false;
    }
    let Some(session) = std::str::from_utf8(bytes).ok().and_then(|text| {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        if value.get("user_type")?.as_str()? != "msa" {
            return None;
        }
        crate::auth::AuthSession::parse(text).ok()
    }) else {
        return false;
    };
    if session.uuid == 0
        || session.expired()
        || !session
            .name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        || session
            .access_token()
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        || session.xuid.as_deref().is_some_and(|value| {
            value.len() > 32 || !value.bytes().all(|byte| byte.is_ascii_digit())
        })
    {
        return false;
    }
    let Ok(mut pending) = PENDING_SESSION.lock() else {
        return false;
    };
    if STARTED.load(Ordering::Acquire) || pending.is_some() {
        return false;
    }
    *pending = Some(PendingSession {
        session,
        server,
        at: Instant::now(),
    });
    true
}

fn valid_server(value: &str) -> bool {
    if value.is_empty()
        || value.len() > 255
        || !value.is_ascii()
        || value
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        || value.contains("://")
        || value.starts_with('-')
    {
        return false;
    }
    if let Ok(address) = value.parse::<std::net::SocketAddr>() {
        return address.port() != 0;
    }
    let (host, port) = value
        .split_once(':')
        .map_or((value, None), |(host, port)| (host, Some(port)));
    if port.is_some_and(|port| port.parse::<u16>().ok().is_none_or(|port| port == 0)) {
        return false;
    }
    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// Consume the protected activity's launch choice and a fresh in-memory session
/// exactly once. An online choice without the validated handoff fails closed.
pub fn configure_launch(root: &std::path::Path) -> Result<LaunchMode, String> {
    use std::io::Read;
    if STARTED.swap(true, Ordering::AcqRel) {
        return Err("The Android game already started".into());
    }
    let mut bytes = Vec::new();
    let request = root.join("launch.json");
    std::fs::File::open(&request)
        .and_then(|file| file.take(4097).read_to_end(&mut bytes))
        .map_err(|_| "The Android launch request is unavailable")?;
    // A new launcher action writes a fresh request. OS process restoration
    // must not replay a consumed local preview after a fatal native crash.
    std::fs::remove_file(request)
        .map_err(|_| "The Android launch request could not be consumed")?;
    if bytes.len() > 4096 {
        return Err("The Android launch request is invalid".into());
    }
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "The Android launch request is invalid")?;
    if value.get("schema").and_then(|value| value.as_u64()) != Some(1) {
        return Err("The Android launch request is invalid".into());
    }
    let pending = PENDING_SESSION
        .lock()
        .map_err(|_| "The Android session is unavailable")?
        .take();
    match (value.get("mode").and_then(|value| value.as_str()), pending) {
        (Some("local_preview"), None) => Ok(LaunchMode::LocalPreview),
        (Some("online"), Some(pending)) if pending.at.elapsed() <= Duration::from_secs(120) && !pending.session.expired() => {
            SESSION.with(|session| *session.borrow_mut() = Some(pending.session));
            Ok(LaunchMode::Online { server: pending.server })
        }
        _ => Err("The Android game session is missing or expired. Return to the launcher and sign in again.".into()),
    }
}

pub(crate) fn take_session() -> Option<crate::auth::AuthSession> {
    SESSION.with(|session| session.borrow_mut().take())
}

pub fn request_back() {
    BACK_REQUESTED.store(true, Ordering::Release);
}

pub(crate) fn take_back() -> bool {
    BACK_REQUESTED.swap(false, Ordering::AcqRel)
}

pub(crate) fn surface_available() -> bool {
    ACTIVITY.with(|activity| {
        activity
            .borrow()
            .as_ref()
            .is_some_and(|app| app.native_window().is_some())
    })
}
pub use winit::platform::android::activity::AndroidApp;

thread_local! {
    static ACTIVITY: RefCell<Option<AndroidApp>> = const { RefCell::new(None) };
    static TOUCH: RefCell<touch::TouchControls> = RefCell::new(default_touch());
    static MENU_FINGER: RefCell<Option<u64>> = const { RefCell::new(None) };
    static SESSION: RefCell<Option<crate::auth::AuthSession>> = const { RefCell::new(None) };
}

fn default_touch() -> touch::TouchControls {
    let mut controls = touch::TouchControls::default();
    // The desktop options remain available through Pause. A custom touch-layout
    // editor has not been connected to this Android preview, so do not offer it.
    controls.settings.button_visibility[touch::Control::Settings as usize] = touch::layout::HIDDEN;
    controls
}

/// Called on android_main before starting any window. Event polling remains on
/// that same thread, as required by android-activity.
pub fn initialize(app: AndroidApp) -> Result<(), String> {
    ACTIVITY.with(|activity| {
        let mut activity = activity.borrow_mut();
        if activity.is_some() {
            return Err("The Android game activity is already initialized".into());
        }
        *activity = Some(app);
        Ok(())
    })
}

pub(crate) fn event_loop() -> Result<EventLoop<()>, winit::error::EventLoopError> {
    let app = ACTIVITY
        .with(|activity| activity.borrow().clone())
        .expect("Android game startup must provide its native activity");
    EventLoop::builder().with_android_app(app).build()
}

/// Primary-finger mouse events let the game's existing title, inventory and
/// settings controls keep their normal hit testing and user-input policy.
pub(crate) fn menu_touch(touch: &winit::event::Touch) -> Vec<winit::event::WindowEvent> {
    use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
    let accepted = MENU_FINGER.with(|finger| {
        let mut finger = finger.borrow_mut();
        if finger.is_none() && touch.phase == TouchPhase::Started {
            *finger = Some(touch.id);
        }
        if *finger != Some(touch.id) {
            return false;
        }
        if matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            *finger = None;
        }
        true
    });
    if !accepted {
        return Vec::new();
    }
    let mut events = vec![WindowEvent::CursorMoved {
        device_id: touch.device_id,
        position: touch.location,
    }];
    if touch.phase != TouchPhase::Moved {
        events.push(WindowEvent::MouseInput {
            device_id: touch.device_id,
            state: if touch.phase == TouchPhase::Started {
                ElementState::Pressed
            } else {
                ElementState::Released
            },
            button: MouseButton::Left,
        });
    }
    events
}

pub(crate) fn clear_touch() {
    TOUCH.with(|touch| touch.borrow_mut().clear());
    MENU_FINGER.with(|finger| *finger.borrow_mut() = None);
    android_runtime::clear_gamepads();
    android_runtime::clear_keypad();
}

pub(crate) struct TouchActions {
    pub turn: [f32; 2],
    pub chat: bool,
    pub settings: bool,
    pub debug: bool,
    pub perspective: bool,
}

pub(crate) fn world_touch(event: &winit::event::Touch, size: [u32; 2]) -> TouchActions {
    use winit::event::TouchPhase;
    TOUCH.with(|state| {
        let mut state = state.borrow_mut();
        state.viewport(size[0], size[1]);
        let point = [
            event.location.x as f32 / size[0].max(1) as f32,
            event.location.y as f32 / size[1].max(1) as f32,
        ];
        let delta = state.update(
            event.id,
            point,
            event.phase == TouchPhase::Started,
            matches!(event.phase, TouchPhase::Ended | TouchPhase::Cancelled),
        );
        TouchActions {
            turn: touch::camera_delta(delta, size[0], size[1], &state.settings),
            chat: std::mem::take(&mut state.chat_requested),
            settings: std::mem::take(&mut state.settings_requested),
            debug: std::mem::take(&mut state.debug_requested),
            perspective: std::mem::take(&mut state.perspective_requested),
        }
    })
}

pub(crate) fn pad_state() -> crate::gamepad::PadState {
    TOUCH
        .with(|state| state.borrow_mut().poll_state())
        .merge(&android_runtime::pad_state())
}

pub(crate) fn draw_touch(batch: &mut crate::hud::HudBatch, atlas: &crate::hud::HudAtlas) {
    TOUCH.with(|state| {
        let mut state = state.borrow_mut();
        state.viewport(batch.width.max(1.0) as u32, batch.height.max(1.0) as u32);
        state.draw(batch, atlas);
    });
}
