//! Foreground process detection: `_NET_ACTIVE_WINDOW` on X11, explicit
//! fallback on Wayland (compositors do not expose a standard global query).

use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::Sender;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};

use crate::{PlatformResult, SessionKind, WindowEvent, WindowWatcher};

/// Best-effort active process name for the current Linux session.
pub fn active_process(session: SessionKind) -> Option<String> {
    match session {
        SessionKind::X11 => x11_active_process(),
        _ => None,
    }
}

fn x11_active_process() -> Option<String> {
    let (conn, screen_num) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;
    let active_atom = conn
        .intern_atom(false, b"_NET_ACTIVE_WINDOW")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let property = conn
        .get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let window = property.value32().and_then(|mut values| values.next())?;
    if window == 0 {
        return None;
    }
    let pid_atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let pid_property = conn
        .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    let pid = pid_property
        .value32()
        .and_then(|mut values| values.next())?;
    process_name_from_pid(pid)
}

fn process_name_from_pid(pid: u32) -> Option<String> {
    if let Ok(path) = fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(name) = path.file_name() {
            return Some(name.to_string_lossy().into_owned());
        }
    }
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
}

pub struct X11WindowWatcher {
    stop: Arc<AtomicBool>,
    last: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl X11WindowWatcher {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            last: Arc::new(Mutex::new(None)),
            thread: None,
        }
    }
}

impl Default for X11WindowWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowWatcher for X11WindowWatcher {
    fn start(&mut self, tx: Sender<WindowEvent>) -> PlatformResult<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        let stop = Arc::clone(&self.stop);
        let last = Arc::clone(&self.last);
        self.thread = Some(std::thread::spawn(move || {
            let mut previous: Option<Option<String>> = None;
            while !stop.load(Ordering::Relaxed) {
                let current = x11_active_process();
                if previous.as_ref() != Some(&current) {
                    if let Ok(mut slot) = last.lock() {
                        *slot = current.clone();
                    }
                    let _ = tx.try_send(WindowEvent {
                        process: current.clone(),
                    });
                    previous = Some(current);
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }));
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread = None;
    }

    fn active_process(&self) -> Option<String> {
        self.last.lock().ok().and_then(|slot| slot.clone())
    }
}

pub struct WaylandWindowWatcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl WaylandWindowWatcher {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
        }
    }
}

impl Default for WaylandWindowWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowWatcher for WaylandWindowWatcher {
    fn start(&mut self, tx: Sender<WindowEvent>) -> PlatformResult<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        let stop = Arc::clone(&self.stop);
        self.thread = Some(std::thread::spawn(move || {
            // Layer-shell compositors do not expose a portable foreground
            // process query. Emit one explicit "unknown" so profiles fall back
            // to the user-selected default.
            let _ = tx.try_send(WindowEvent { process: None });
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(1000));
            }
        }));
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread = None;
    }

    fn active_process(&self) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_our_own_process_name() {
        let name = process_name_from_pid(std::process::id());
        assert!(name.is_some());
        assert!(!name.unwrap().is_empty());
    }
}
