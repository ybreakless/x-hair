//! Native platform backends for X-Hair.
//!
//! Everything here is OS-native and deliberately hook-free: layered/ARGB
//! windows for the overlay, Raw Input or evdev for weapon-slot switching, and
//! window-manager queries for active-game detection.

use crossbeam_channel::Sender;
use thiserror::Error;
use xhair_core::{KeyCode, MouseButton};

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "windows")]
pub mod windows;

/// One rendered crosshair frame, ready for the OS compositor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayFrame {
    pub width: u32,
    pub height: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    /// Premultiplied BGRA, row-major, `width * height * 4` bytes.
    pub bgra_premultiplied: Vec<u8>,
}

impl OverlayFrame {
    pub fn new(width: u32, height: u32, offset_x: i32, offset_y: i32, bgra: Vec<u8>) -> Self {
        Self {
            width,
            height,
            offset_x,
            offset_y,
            bgra_premultiplied: bgra,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    Windows,
    X11,
    Wayland,
    Unknown,
}

impl SessionKind {
    pub const fn label(self) -> &'static str {
        match self {
            SessionKind::Windows => "Windows",
            SessionKind::X11 => "X11",
            SessionKind::Wayland => "Wayland",
            SessionKind::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    KeyDown(KeyCode),
    KeyUp(KeyCode),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    Wheel(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowEvent {
    pub process: Option<String>,
}

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("this platform backend is not available: {0}")]
    Unsupported(String),
    #[error("backend error: {0}")]
    Backend(String),
    #[error("missing permission: {0}")]
    Permission(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type PlatformResult<T> = Result<T, PlatformError>;

/// A transparent, click-through, always-on-top crosshair surface.
pub trait OverlayBackend {
    /// Render `frame` and show the overlay if it was hidden.
    fn show(&mut self, frame: &OverlayFrame) -> PlatformResult<()>;
    /// Repaint an already visible overlay.
    fn update(&mut self, frame: &OverlayFrame) -> PlatformResult<()>;
    fn hide(&mut self) -> PlatformResult<()>;
    fn is_visible(&self) -> bool;
    /// Re-assert topmost z-order when games switch to borderless fullscreen.
    fn set_keep_above(&mut self, enabled: bool) -> PlatformResult<()>;
}

/// Passive global keyboard/mouse listener. Never grabs or injects input.
pub trait InputListener: Send {
    fn start(&mut self, tx: Sender<InputEvent>) -> PlatformResult<()>;
    fn stop(&mut self);
    /// Human-readable fix if global input is unavailable (e.g. Linux groups).
    fn permission_hint(&self) -> Option<String>;
}

/// Watches the foreground application without polling the game.
pub trait WindowWatcher: Send {
    fn start(&mut self, tx: Sender<WindowEvent>) -> PlatformResult<()>;
    fn stop(&mut self);
    fn active_process(&self) -> Option<String>;
}

/// Platform-specific startup configuration (DPI awareness on Windows).
pub fn configure_process() {
    #[cfg(target_os = "windows")]
    windows::configure_process_dpi();
}

/// What kind of session we are running in.
pub fn session_kind() -> SessionKind {
    #[cfg(target_os = "windows")]
    {
        SessionKind::Windows
    }
    #[cfg(target_os = "linux")]
    {
        linux::session_kind()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        SessionKind::Unknown
    }
}

/// Create the best available overlay backend for this session.
pub fn create_overlay() -> PlatformResult<Box<dyn OverlayBackend>> {
    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(windows::overlay::WindowsOverlay::new()?))
    }
    #[cfg(target_os = "linux")]
    {
        linux::create_overlay()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Err(PlatformError::Unsupported(std::env::consts::OS.to_string()))
    }
}

/// Create the passive input listener for this platform.
pub fn create_input_listener() -> Box<dyn InputListener> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::input::WindowsInputListener::new())
    }
    #[cfg(target_os = "linux")]
    {
        linux::create_input_listener()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Box::new(UnsupportedInputListener)
    }
}

/// Create the active-window watcher for this platform.
pub fn create_window_watcher() -> Box<dyn WindowWatcher> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::active_window::WindowsWindowWatcher::new())
    }
    #[cfg(target_os = "linux")]
    {
        linux::create_window_watcher()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        Box::new(UnsupportedWindowWatcher)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct UnsupportedInputListener;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl InputListener for UnsupportedInputListener {
    fn start(&mut self, _tx: Sender<InputEvent>) -> PlatformResult<()> {
        Err(PlatformError::Unsupported(std::env::consts::OS.to_string()))
    }
    fn stop(&mut self) {}
    fn permission_hint(&self) -> Option<String> {
        None
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
struct UnsupportedWindowWatcher;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl WindowWatcher for UnsupportedWindowWatcher {
    fn start(&mut self, _tx: Sender<WindowEvent>) -> PlatformResult<()> {
        Err(PlatformError::Unsupported(std::env::consts::OS.to_string()))
    }
    fn stop(&mut self) {}
    fn active_process(&self) -> Option<String> {
        None
    }
}
