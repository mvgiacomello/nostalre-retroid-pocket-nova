//! Android's on-screen keyboard, up while a text field reads the keys. Its keys arrive as ordinary key events
//! (NativeActivity has no text connection), which `UiContext` already types.
//!
//! The show is explicit: winit's `set_ime_allowed` asks for an implicit one, which Android refuses while a
//! controller or a hardware keyboard is in use, the handheld's case.

#[cfg(target_os = "android")]
use std::sync::OnceLock;

#[cfg(target_os = "android")]
use winit::platform::android::activity::AndroidApp;

#[cfg(target_os = "android")]
static ANDROID_APP: OnceLock<AndroidApp> = OnceLock::new();

/// Kept from `android_main`, for the keyboard and the window's flags
#[cfg(target_os = "android")]
pub(crate) fn set_android_app(app: &AndroidApp) {
    let _ = ANDROID_APP.set(app.clone());
}

#[cfg(target_os = "android")]
pub(crate) fn android_app() -> Option<&'static AndroidApp> {
    ANDROID_APP.get()
}

/// What the keyboard should do this frame
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Show,
    Hide,
}

/// Whether the keyboard is up, as last asked
#[derive(Debug, Default)]
pub(crate) struct SoftKeyboard {
    shown: bool,
}

impl SoftKeyboard {
    /// Whether a text field read the keys last frame
    pub(crate) fn is_typing(&self) -> bool {
        self.shown
    }

    /// How much of the screen's bottom it covers now, in pixels: nothing once the player put it away
    pub(crate) fn covered_px(&self) -> f32 {
        if self.shown { keyboard_height() } else { 0.0 }
    }

    /// After the UI is built: `typing`, a text field read the keys; `tapped`, the player tapped it (the keyboard
    /// comes back if they put it away)
    pub(crate) fn frame(&mut self, typing: bool, tapped: bool) {
        if let Some(change) = self.change(typing, tapped) {
            apply(change);
        }
    }

    fn change(&mut self, typing: bool, tapped: bool) -> Option<Change> {
        let change = match (self.shown, typing) {
            (false, true) => Change::Show,
            (true, true) if tapped => Change::Show,
            (true, false) => Change::Hide,
            _ => return None,
        };
        self.shown = typing;
        Some(change)
    }
}

/// Runs `call` on the running activity (GameActivity.kt), from the client's own thread
#[cfg(target_os = "android")]
pub(crate) fn with_activity<T>(
    app: &AndroidApp,
    call: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    // SAFETY: both pointers are the running app's and outlive it; the activity is a global reference, which JObject
    // does not delete
    let (vm, activity) = unsafe {
        (
            jni::JavaVM::from_raw(app.vm_as_ptr().cast())?,
            jni::objects::JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    let mut env = vm.attach_current_thread_permanently()?;
    let told = call(&mut env, &activity);
    if told.is_err() {
        // left pending, it would end the app at the next call into Java
        env.exception_clear()?;
    }
    told
}

/// As the activity last heard it from its window's insets
#[cfg(target_os = "android")]
fn keyboard_height() -> f32 {
    let height = android_app().map(|app| {
        with_activity(app, |env, activity| {
            env.call_method(activity, "keyboardHeight", "()I", &[])?.i()
        })
    });
    match height {
        Some(Ok(px)) => px as f32,
        Some(Err(e)) => {
            tracing::debug!("cannot ask Android for the keyboard's height: {e}");
            0.0
        }
        None => 0.0,
    }
}

#[cfg(not(target_os = "android"))]
fn keyboard_height() -> f32 {
    0.0
}

#[cfg(target_os = "android")]
fn apply(change: Change) {
    let Some(app) = android_app() else {
        return;
    };
    match change {
        Change::Show => app.show_soft_input(false),
        Change::Hide => app.hide_soft_input(false),
    }
}

#[cfg(not(target_os = "android"))]
fn apply(_: Change) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_when_typing_starts_and_hides_when_it_stops() {
        let mut kb = SoftKeyboard::default();
        assert_eq!(kb.change(true, false), Some(Change::Show));
        assert_eq!(kb.change(true, false), None);
        assert_eq!(kb.change(false, false), Some(Change::Hide));
        assert_eq!(kb.change(false, false), None);
    }

    #[test]
    fn a_tap_on_the_field_shows_it_again() {
        let mut kb = SoftKeyboard::default();
        kb.change(true, false);
        assert_eq!(kb.change(true, true), Some(Change::Show));
    }
}
