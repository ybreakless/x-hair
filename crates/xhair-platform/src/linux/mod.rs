//! Linux session detection and backend selection.

pub mod active_window;
pub mod evdev_input;
pub mod wayland_overlay;
pub mod x11_overlay;

use crate::{
    InputListener, OverlayBackend, PlatformError, PlatformResult, SessionKind, WindowWatcher,
};

pub fn session_kind() -> SessionKind {
    let has = |name: &str| {
        std::env::var_os(name)
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    };
    if has("WAYLAND_DISPLAY") {
        SessionKind::Wayland
    } else if has("DISPLAY") {
        SessionKind::X11
    } else {
        SessionKind::Unknown
    }
}

pub fn create_overlay() -> PlatformResult<Box<dyn OverlayBackend>> {
    match session_kind() {
        SessionKind::Wayland => match wayland_overlay::WaylandOverlay::new() {
            Ok(overlay) => Ok(Box::new(overlay)),
            Err(_) if std::env::var_os("DISPLAY").is_some() => {
                Ok(Box::new(x11_overlay::X11Overlay::new()?))
            }
            Err(error) => Err(error),
        },
        SessionKind::X11 => Ok(Box::new(x11_overlay::X11Overlay::new()?)),
        SessionKind::Unknown => Err(PlatformError::Unsupported(
            "neither WAYLAND_DISPLAY nor DISPLAY is set".to_string(),
        )),
        SessionKind::Windows => Err(PlatformError::Unsupported(
            "Windows session on a Linux build".to_string(),
        )),
    }
}

pub fn create_input_listener() -> Box<dyn InputListener> {
    Box::new(evdev_input::EvdevInputListener::new())
}

pub fn create_window_watcher() -> Box<dyn WindowWatcher> {
    match session_kind() {
        SessionKind::Wayland => Box::new(active_window::WaylandWindowWatcher::new()),
        _ => Box::new(active_window::X11WindowWatcher::new()),
    }
}
