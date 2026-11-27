//! Raw Input based passive keyboard/mouse listener for Windows.

use std::{
    ffi::c_void,
    mem::size_of,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

use crossbeam_channel::Sender;
use parking_lot::Mutex;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{
            Input::KeyboardAndMouse::{
                VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
                VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB,
            },
            Input::{
                GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
                RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                PostThreadMessageW, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG,
                RI_MOUSE_BUTTON_4_DOWN, RI_MOUSE_BUTTON_4_UP, RI_MOUSE_BUTTON_5_DOWN,
                RI_MOUSE_BUTTON_5_UP, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP,
                RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_UP, RI_MOUSE_RIGHT_BUTTON_DOWN,
                RI_MOUSE_RIGHT_BUTTON_UP, RI_MOUSE_WHEEL, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT,
                WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW,
            },
        },
    },
};

use crate::{InputEvent, InputListener, PlatformError, PlatformResult};
use xhair_core::{KeyCode, MouseButton};

const CLASS_NAME: PCWSTR = w!("X-HairRawInputWindow");
const HID_USAGE_PAGE_GENERIC: u16 = 1;
const HID_USAGE_GENERIC_MOUSE: u16 = 2;
const HID_USAGE_GENERIC_KEYBOARD: u16 = 6;

static INPUT_SENDER: Mutex<Option<Sender<InputEvent>>> = Mutex::new(None);

pub struct WindowsInputListener {
    thread_id: Arc<AtomicU32>,
    join: Option<thread::JoinHandle<()>>,
}

impl WindowsInputListener {
    pub fn new() -> Self {
        Self {
            thread_id: Arc::new(AtomicU32::new(0)),
            join: None,
        }
    }
}

impl Default for WindowsInputListener {
    fn default() -> Self {
        Self::new()
    }
}

impl InputListener for WindowsInputListener {
    fn start(&mut self, tx: Sender<InputEvent>) -> PlatformResult<()> {
        if self.join.is_some() {
            return Ok(());
        }
        *INPUT_SENDER.lock() = Some(tx);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread_id = self.thread_id.clone();
        let join = thread::Builder::new()
            .name("xhair-input".to_string())
            .spawn(move || run(ready_tx, thread_id))
            .map_err(|error| PlatformError::Backend(format!("input thread: {error}")))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => {
                self.join = Some(join);
                Ok(())
            }
            Ok(Err(error)) => {
                *INPUT_SENDER.lock() = None;
                Err(error)
            }
            Err(_) => {
                *INPUT_SENDER.lock() = None;
                Err(PlatformError::Backend(
                    "input thread did not initialise in time".to_string(),
                ))
            }
        }
    }

    fn stop(&mut self) {
        *INPUT_SENDER.lock() = None;
        let id = self.thread_id.load(Ordering::Acquire);
        if id != 0 {
            unsafe {
                let _ = PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    fn permission_hint(&self) -> Option<String> {
        None
    }
}

impl Drop for WindowsInputListener {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn input_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    if message == WM_INPUT {
        unsafe {
            decode_raw_input(lparam);
        }
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe fn decode_raw_input(lparam: LPARAM) {
    let handle = HRAWINPUT(lparam.0 as *mut c_void);
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    let mut size = 0u32;
    let probe = unsafe { GetRawInputData(handle, RID_INPUT, None, &mut size, header_size) };
    if probe == u32::MAX || size == 0 {
        return;
    }
    let words = (size as usize).div_ceil(size_of::<u64>());
    let mut buffer = vec![0u64; words.max(1)];
    let mut received = size;
    let read = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT,
            Some(buffer.as_mut_ptr() as *mut c_void),
            &mut received,
            header_size,
        )
    };
    if read != size {
        return;
    }
    let raw = unsafe { &*(buffer.as_ptr() as *const RAWINPUT) };
    let sender = INPUT_SENDER.lock().clone();
    let Some(sender) = sender else {
        return;
    };
    match raw.header.dwType {
        1 => {
            let keyboard = unsafe { raw.data.keyboard };
            let Some(name) = key_name(keyboard.VKey) else {
                return;
            };
            let key = KeyCode::new(name);
            let event = match keyboard.Message {
                WM_KEYUP | WM_SYSKEYUP => InputEvent::KeyUp(key),
                WM_KEYDOWN | WM_SYSKEYDOWN => InputEvent::KeyDown(key),
                _ => return,
            };
            let _ = sender.send(event);
        }
        0 => {
            let mouse = unsafe { raw.data.mouse };
            let buttons = unsafe { mouse.Anonymous.Anonymous };
            let flags = buttons.usButtonFlags as u32;
            let emit = |button: MouseButton, down: bool| {
                let event = if down {
                    InputEvent::MouseDown(button)
                } else {
                    InputEvent::MouseUp(button)
                };
                let _ = sender.send(event);
            };
            if flags & RI_MOUSE_LEFT_BUTTON_DOWN != 0 {
                emit(MouseButton::Left, true);
            }
            if flags & RI_MOUSE_LEFT_BUTTON_UP != 0 {
                emit(MouseButton::Left, false);
            }
            if flags & RI_MOUSE_RIGHT_BUTTON_DOWN != 0 {
                emit(MouseButton::Right, true);
            }
            if flags & RI_MOUSE_RIGHT_BUTTON_UP != 0 {
                emit(MouseButton::Right, false);
            }
            if flags & RI_MOUSE_MIDDLE_BUTTON_DOWN != 0 {
                emit(MouseButton::Middle, true);
            }
            if flags & RI_MOUSE_MIDDLE_BUTTON_UP != 0 {
                emit(MouseButton::Middle, false);
            }
            if flags & RI_MOUSE_BUTTON_4_DOWN != 0 {
                emit(MouseButton::Button4, true);
            }
            if flags & RI_MOUSE_BUTTON_4_UP != 0 {
                emit(MouseButton::Button4, false);
            }
            if flags & RI_MOUSE_BUTTON_5_DOWN != 0 {
                emit(MouseButton::Button5, true);
            }
            if flags & RI_MOUSE_BUTTON_5_UP != 0 {
                emit(MouseButton::Button5, false);
            }
            if flags & RI_MOUSE_WHEEL != 0 {
                let delta = buttons.usButtonData as i16 as i32 / 120;
                let _ = sender.send(InputEvent::Wheel(delta));
            }
        }
        _ => {}
    }
}

fn key_name(vk: u16) -> Option<String> {
    if (0x30..=0x39).contains(&vk) {
        return Some(format!("Digit{}", vk - 0x30));
    }
    if (0x41..=0x5A).contains(&vk) {
        return Some(char::from((vk - 0x41) as u8 + b'A').to_string());
    }
    if (0x70..=0x7B).contains(&vk) {
        return Some(format!("F{}", vk - 0x70 + 1));
    }
    let name = match vk {
        v if v == VK_SHIFT.0 || v == VK_LSHIFT.0 || v == VK_RSHIFT.0 => "Shift",
        v if v == VK_CONTROL.0 || v == VK_LCONTROL.0 || v == VK_RCONTROL.0 => "Control",
        v if v == VK_MENU.0 || v == VK_LMENU.0 || v == VK_RMENU.0 => "Alt",
        v if v == VK_LWIN.0 || v == VK_RWIN.0 => "Super",
        v if v == VK_SPACE.0 => "Space",
        v if v == VK_ESCAPE.0 => "Escape",
        v if v == VK_TAB.0 => "Tab",
        v if v == VK_BACK.0 => "Backspace",
        _ => return None,
    };
    Some(name.to_string())
}

fn run(ready: std::sync::mpsc::Sender<PlatformResult<()>>, thread_id: Arc<AtomicU32>) {
    unsafe {
        let module = match GetModuleHandleW(None) {
            Ok(module) => module,
            Err(error) => {
                let _ = ready.send(Err(PlatformError::Backend(format!(
                    "GetModuleHandleW: {error}"
                ))));
                return;
            }
        };
        let instance = HINSTANCE(module.0);
        let class = WNDCLASSW {
            style: windows::Win32::UI::WindowsAndMessaging::WNDCLASS_STYLES(0),
            lpfnWndProc: Some(input_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(std::ptr::null_mut()),
            hCursor: windows::Win32::UI::WindowsAndMessaging::HCURSOR(std::ptr::null_mut()),
            hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(std::ptr::null_mut()),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: CLASS_NAME,
        };
        let _ = RegisterClassW(&class);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            w!("X-Hair Raw Input"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = ready.send(Err(PlatformError::Backend(format!(
                    "CreateWindowExW: {error}"
                ))));
                return;
            }
        };
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC,
                usUsage: HID_USAGE_GENERIC_KEYBOARD,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC,
                usUsage: HID_USAGE_GENERIC_MOUSE,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
        ];
        if let Err(error) = RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) {
            let _ = DestroyWindow(hwnd);
            let _ = ready.send(Err(PlatformError::Backend(format!(
                "RegisterRawInputDevices: {error}"
            ))));
            return;
        }
        thread_id.store(GetCurrentThreadId(), Ordering::Release);
        let _ = ready.send(Ok(()));

        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = DestroyWindow(hwnd);
    }
}
