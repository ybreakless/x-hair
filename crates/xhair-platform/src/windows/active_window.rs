//! Foreground process detection through documented Win32 window queries.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::Sender;
use parking_lot::Mutex;
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::{PlatformResult, WindowEvent, WindowWatcher};

/// Best-effort file name of the current foreground process.
pub fn active_process() -> Option<String> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        process_name_from_pid(pid)
    }
}

fn process_name_from_pid(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
    }
}

pub struct WindowsWindowWatcher {
    stop: Arc<AtomicBool>,
    last: Arc<Mutex<Option<String>>>,
    thread: Option<JoinHandle<()>>,
}

impl WindowsWindowWatcher {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            last: Arc::new(Mutex::new(None)),
            thread: None,
        }
    }
}

impl Default for WindowsWindowWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowWatcher for WindowsWindowWatcher {
    fn start(&mut self, tx: Sender<WindowEvent>) -> PlatformResult<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        let stop = Arc::clone(&self.stop);
        let last = Arc::clone(&self.last);
        self.thread = Some(
            std::thread::Builder::new()
                .name("xhair-window".to_string())
                .spawn(move || {
                    let mut previous: Option<Option<String>> = None;
                    while !stop.load(Ordering::Relaxed) {
                        let current = active_process();
                        if previous.as_ref() != Some(&current) {
                            *last.lock() = current.clone();
                            let _ = tx.try_send(WindowEvent {
                                process: current.clone(),
                            });
                            previous = Some(current);
                        }
                        std::thread::sleep(Duration::from_millis(300));
                    }
                })?,
        );
        Ok(())
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread = None;
    }

    fn active_process(&self) -> Option<String> {
        self.last.lock().clone()
    }
}
