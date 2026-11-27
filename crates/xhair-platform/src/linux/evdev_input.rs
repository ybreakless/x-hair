//! Passive `/dev/input/event*` listener used for weapon-slot switching.
//!
//! Reading evdev is not injection and not a hook: devices are opened read-only
//! and never grabbed, so the game still receives every event first.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crossbeam_channel::Sender;
use evdev::{EventType, KeyCode, RelativeAxisCode};
use xhair_core::{KeyCode as XKeyCode, MouseButton};

use crate::{InputEvent, InputListener, PlatformError, PlatformResult};

pub const PERMISSION_HINT: &str = "Global crosshair switching needs input-device access. Run: sudo usermod -aG input $USER (then log out and back in), or install the X-Hair udev rule from the README.";

pub struct EvdevInputListener {
    threads: Vec<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    permission_hint: Arc<Mutex<Option<String>>>,
    started: bool,
}

impl EvdevInputListener {
    pub fn new() -> Self {
        Self {
            threads: Vec::new(),
            stop: Arc::new(AtomicBool::new(false)),
            permission_hint: Arc::new(Mutex::new(None)),
            started: false,
        }
    }
}

impl Default for EvdevInputListener {
    fn default() -> Self {
        Self::new()
    }
}

impl InputListener for EvdevInputListener {
    fn start(&mut self, tx: Sender<InputEvent>) -> PlatformResult<()> {
        if self.started {
            return Ok(());
        }
        self.started = true;
        if let Some(hint) = detect_permission_problem() {
            if let Ok(mut slot) = self.permission_hint.lock() {
                *slot = Some(hint);
            }
        }

        for (_path, mut device) in evdev::enumerate() {
            let has_keys = device.supported_keys().is_some();
            let has_relative = device.supported_relative_axes().is_some();
            if !has_keys && !has_relative {
                continue;
            }
            let tx = tx.clone();
            let stop = Arc::clone(&self.stop);
            let name = device.name().unwrap_or("input").to_string();
            let handle = std::thread::Builder::new()
                .name(format!("xhair-evdev-{name}"))
                .spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        match device.fetch_events() {
                            Ok(events) => {
                                for event in events {
                                    if stop.load(Ordering::Relaxed) {
                                        return;
                                    }
                                    if let Some(input) = translate(event) {
                                        // Non-blocking: a slow UI never stalls input.
                                        let _ = tx.try_send(input);
                                    }
                                }
                            }
                            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                            Err(_) => return,
                        }
                    }
                })
                .map_err(|error| PlatformError::Backend(error.to_string()))?;
            self.threads.push(handle);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.threads.clear();
    }

    fn permission_hint(&self) -> Option<String> {
        self.permission_hint
            .lock()
            .ok()
            .and_then(|hint| hint.clone())
    }
}

impl Drop for EvdevInputListener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn mouse_button(code: KeyCode) -> Option<MouseButton> {
    if code == KeyCode::BTN_LEFT {
        Some(MouseButton::Left)
    } else if code == KeyCode::BTN_RIGHT {
        Some(MouseButton::Right)
    } else if code == KeyCode::BTN_MIDDLE {
        Some(MouseButton::Middle)
    } else if code == KeyCode::BTN_SIDE {
        Some(MouseButton::Button4)
    } else if code == KeyCode::BTN_EXTRA {
        Some(MouseButton::Button5)
    } else {
        None
    }
}

fn translate(event: evdev::InputEvent) -> Option<InputEvent> {
    match event.event_type() {
        EventType::KEY => {
            let code = KeyCode(event.code());
            let value = event.value();
            if let Some(button) = mouse_button(code) {
                return match value {
                    1 => Some(InputEvent::MouseDown(button)),
                    0 => Some(InputEvent::MouseUp(button)),
                    _ => None,
                };
            }
            let name = key_name(code)?;
            match value {
                1 | 2 => Some(InputEvent::KeyDown(XKeyCode::new(name))),
                0 => Some(InputEvent::KeyUp(XKeyCode::new(name))),
                _ => None,
            }
        }
        EventType::RELATIVE => {
            let code = event.code();
            let value = event.value();
            if value != 0 && code == RelativeAxisCode::REL_WHEEL.0 {
                Some(InputEvent::Wheel(value))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn key_name(code: KeyCode) -> Option<String> {
    let name = format!("{code:?}");
    match name.as_str() {
        "KEY_LEFTALT" | "KEY_RIGHTALT" => return Some("Alt".to_string()),
        "KEY_LEFTSHIFT" | "KEY_RIGHTSHIFT" => return Some("Shift".to_string()),
        "KEY_LEFTCTRL" | "KEY_RIGHTCTRL" => return Some("Control".to_string()),
        "KEY_LEFTMETA" | "KEY_RIGHTMETA" => return Some("Super".to_string()),
        _ => {}
    }
    let rest = name.strip_prefix("KEY_")?;
    if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
        return Some(format!("Digit{rest}"));
    }
    Some(rest.to_string())
}

fn detect_permission_problem() -> Option<String> {
    let entries = fs::read_dir("/dev/input").ok()?;
    let mut event_files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("event"))
        })
        .collect();
    event_files.sort();
    if event_files.is_empty() {
        return None;
    }
    let mut saw_permission_error = false;
    for path in &event_files {
        match fs::File::open(path) {
            Ok(_) => return None,
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                saw_permission_error = true;
            }
            Err(_) => {}
        }
    }
    if saw_permission_error {
        Some(PERMISSION_HINT.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_are_stable() {
        assert_eq!(key_name(KeyCode::KEY_1).as_deref(), Some("Digit1"));
        assert_eq!(key_name(KeyCode::KEY_X).as_deref(), Some("X"));
        assert_eq!(key_name(KeyCode::KEY_F2).as_deref(), Some("F2"));
        assert_eq!(key_name(KeyCode::KEY_LEFTSHIFT).as_deref(), Some("Shift"));
    }

    #[test]
    fn mouse_buttons_map() {
        assert_eq!(mouse_button(KeyCode::BTN_LEFT), Some(MouseButton::Left));
        assert_eq!(mouse_button(KeyCode::BTN_SIDE), Some(MouseButton::Button4));
        assert_eq!(mouse_button(KeyCode::KEY_A), None);
    }
}
