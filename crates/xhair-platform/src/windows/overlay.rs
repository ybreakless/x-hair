//! Layered, click-through overlay window for Windows.

use std::{ffi::c_void, mem::size_of, sync::atomic::Ordering, thread, time::Duration};

use crossbeam_channel::{unbounded, Receiver, Sender};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, POINT, SIZE, WPARAM},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
            SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
                GetSystemMetrics, PostQuitMessage, PostThreadMessageW, RegisterClassW,
                SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
                EVENT_SYSTEM_FOREGROUND, HWND_MESSAGE, HWND_TOPMOST, MSG, SM_CXSCREEN, SM_CYSCREEN,
                SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
                WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WNDCLASSW,
                WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

use crate::{OverlayBackend, OverlayFrame, PlatformError, PlatformResult};

use std::sync::{
    atomic::{AtomicBool, AtomicIsize, AtomicU32},
    Arc,
};

const WAKE_MESSAGE: u32 = WM_APP + 1;
const CLASS_NAME: PCWSTR = w!("X-HairOverlayWindow");

static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static KEEP_ABOVE: AtomicBool = AtomicBool::new(true);

pub fn configure_process_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

enum OverlayCommand {
    Show(OverlayFrame),
    Update(OverlayFrame),
    Hide,
    KeepAbove(bool),
    Quit,
}

struct Shared {
    hwnd: AtomicIsize,
    thread_id: AtomicU32,
    visible: AtomicBool,
}

pub struct WindowsOverlay {
    tx: Sender<OverlayCommand>,
    shared: Arc<Shared>,
    join: Option<thread::JoinHandle<()>>,
}

impl WindowsOverlay {
    pub fn new() -> PlatformResult<Self> {
        let (tx, rx) = unbounded();
        let shared = Arc::new(Shared {
            hwnd: AtomicIsize::new(0),
            thread_id: AtomicU32::new(0),
            visible: AtomicBool::new(false),
        });
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread_shared = shared.clone();
        let join = thread::Builder::new()
            .name("xhair-overlay".to_string())
            .spawn(move || run(rx, thread_shared, ready_tx))
            .map_err(|error| PlatformError::Backend(format!("overlay thread: {error}")))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                tx,
                shared,
                join: Some(join),
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(PlatformError::Backend(
                "overlay thread did not initialise in time".to_string(),
            )),
        }
    }

    fn send(&self, command: OverlayCommand) {
        let _ = self.tx.send(command);
        self.wake();
    }

    fn wake(&self) {
        let id = self.shared.thread_id.load(Ordering::Acquire);
        if id != 0 {
            unsafe {
                let _ = PostThreadMessageW(id, WAKE_MESSAGE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl OverlayBackend for WindowsOverlay {
    fn show(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.send(OverlayCommand::Show(frame.clone()));
        Ok(())
    }

    fn update(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.send(OverlayCommand::Update(frame.clone()));
        Ok(())
    }

    fn hide(&mut self) -> PlatformResult<()> {
        self.send(OverlayCommand::Hide);
        Ok(())
    }

    fn is_visible(&self) -> bool {
        self.shared.visible.load(Ordering::Acquire)
    }

    fn set_keep_above(&mut self, enabled: bool) -> PlatformResult<()> {
        self.send(OverlayCommand::KeepAbove(enabled));
        Ok(())
    }
}

impl Drop for WindowsOverlay {
    fn drop(&mut self) {
        self.send(OverlayCommand::Quit);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        unsafe {
            let _ = PostThreadMessageW(
                self.shared.thread_id.load(Ordering::Acquire),
                WM_APP + 2,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

unsafe extern "system" fn overlay_wndproc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

unsafe extern "system" fn foreground_hook(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if !KEEP_ABOVE.load(Ordering::Relaxed) {
        return;
    }
    let raw = OVERLAY_HWND.load(Ordering::Relaxed);
    if raw == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            HWND(raw as *mut c_void),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        );
    }
}

struct Surface {
    hwnd: HWND,
    memory_dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Surface {
    unsafe fn new(hwnd: HWND) -> PlatformResult<Self> {
        let memory_dc = unsafe { CreateCompatibleDC(None) };
        if memory_dc.0.is_null() {
            return Err(PlatformError::Backend(
                "CreateCompatibleDC returned null".to_string(),
            ));
        }
        Ok(Self {
            hwnd,
            memory_dc,
            bitmap: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            width: 0,
            height: 0,
        })
    }

    unsafe fn resize(&mut self, width: u32, height: u32) -> PlatformResult<()> {
        if self.width == width && self.height == height && !self.bitmap.0.is_null() {
            return Ok(());
        }
        unsafe {
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
                self.bitmap = HBITMAP::default();
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                Some(self.memory_dc),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            )
            .map_err(|error| PlatformError::Backend(format!("CreateDIBSection: {error}")))?;
            let _ = SelectObject(self.memory_dc, HGDIOBJ(bitmap.0));
            self.bitmap = bitmap;
            self.bits = bits as *mut u8;
            self.width = width;
            self.height = height;
        }
        Ok(())
    }

    unsafe fn present(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        if frame.width == 0 || frame.height == 0 {
            return Ok(());
        }
        let expected = frame.width as usize * frame.height as usize * 4;
        if frame.bgra_premultiplied.len() != expected {
            return Err(PlatformError::Backend(format!(
                "frame has {} bytes, expected {expected}",
                frame.bgra_premultiplied.len()
            )));
        }
        unsafe {
            self.resize(frame.width, frame.height)?;
            std::ptr::copy_nonoverlapping(frame.bgra_premultiplied.as_ptr(), self.bits, expected);

            let screen_width = GetSystemMetrics(SM_CXSCREEN);
            let screen_height = GetSystemMetrics(SM_CYSCREEN);
            let destination = POINT {
                x: (screen_width - frame.width as i32) / 2 + frame.offset_x,
                y: (screen_height - frame.height as i32) / 2 + frame.offset_y,
            };
            let size = SIZE {
                cx: frame.width as i32,
                cy: frame.height as i32,
            };
            let source = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let screen_dc = GetDC(None);
            let result = UpdateLayeredWindow(
                self.hwnd,
                Some(screen_dc),
                Some(&destination as *const POINT),
                Some(&size as *const SIZE),
                Some(self.memory_dc),
                Some(&source as *const POINT),
                COLORREF(0),
                Some(&blend as *const BLENDFUNCTION),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen_dc);
            result.map_err(|error| PlatformError::Backend(format!("UpdateLayeredWindow: {error}")))
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            }
            if !self.memory_dc.0.is_null() {
                let _ = DeleteDC(self.memory_dc);
            }
        }
    }
}

fn run(
    rx: Receiver<OverlayCommand>,
    shared: Arc<Shared>,
    ready: std::sync::mpsc::Sender<PlatformResult<()>>,
) {
    configure_process_dpi();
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
            lpfnWndProc: Some(overlay_wndproc),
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

        let ex_style = WINDOW_EX_STYLE(
            WS_EX_LAYERED.0
                | WS_EX_TRANSPARENT.0
                | WS_EX_TOPMOST.0
                | WS_EX_TOOLWINDOW.0
                | WS_EX_NOACTIVATE.0,
        );
        let hwnd = match CreateWindowExW(
            ex_style,
            CLASS_NAME,
            w!("X-Hair Overlay"),
            WS_POPUP,
            0,
            0,
            16,
            16,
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

        OVERLAY_HWND.store(hwnd.0 as isize, Ordering::Release);
        shared.hwnd.store(hwnd.0 as isize, Ordering::Release);
        shared.thread_id.store(
            windows::Win32::System::Threading::GetCurrentThreadId(),
            Ordering::Release,
        );

        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut surface = match Surface::new(hwnd) {
            Ok(surface) => surface,
            Err(error) => {
                let _ = DestroyWindow(hwnd);
                let _ = ready.send(Err(error));
                return;
            }
        };

        let _ = ready.send(Ok(()));

        let mut message: MSG = std::mem::zeroed();
        'pump: while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if message.message == WAKE_MESSAGE {
                while let Ok(command) = rx.try_recv() {
                    match command {
                        OverlayCommand::Show(frame) => {
                            if let Err(_error) = surface.present(&frame) {
                                // The frame is dropped; the next update retries.
                            }
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                            shared.visible.store(true, Ordering::Release);
                            if KEEP_ABOVE.load(Ordering::Relaxed) {
                                let _ = SetWindowPos(
                                    hwnd,
                                    Some(HWND_TOPMOST),
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                                );
                            }
                        }
                        OverlayCommand::Update(frame) => {
                            if shared.visible.load(Ordering::Acquire) {
                                let _ = surface.present(&frame);
                            }
                        }
                        OverlayCommand::Hide => {
                            let _ = ShowWindow(hwnd, SW_HIDE);
                            shared.visible.store(false, Ordering::Release);
                        }
                        OverlayCommand::KeepAbove(enabled) => {
                            KEEP_ABOVE.store(enabled, Ordering::Relaxed);
                            if enabled {
                                let _ = SetWindowPos(
                                    hwnd,
                                    Some(HWND_TOPMOST),
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                                );
                            }
                        }
                        OverlayCommand::Quit => {
                            PostQuitMessage(0);
                            break 'pump;
                        }
                    }
                }
            } else {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }

        let _ = UnhookWinEvent(hook);
        let _ = DestroyWindow(hwnd);
        shared.visible.store(false, Ordering::Release);
        OVERLAY_HWND.store(0, Ordering::Release);
        shared.hwnd.store(0, Ordering::Release);
    }
}
