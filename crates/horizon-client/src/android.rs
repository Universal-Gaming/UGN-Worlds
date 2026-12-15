//! Native activity state for the existing game's winit startup paths.
use horizon_client_render::{android_runtime, touch};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use winit::event_loop::EventLoop;
use winit::platform::android::EventLoopBuilderExtAndroid;
static BACK_REQUESTED: AtomicBool = AtomicBool::new(false);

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
