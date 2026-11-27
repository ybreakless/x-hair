//! Wayland overlay via `zwlr_layer_shell_v1` on the Overlay layer with an
//! empty wl_region input shape. Pixels are blitted through wl_shm only when a
//! new frame is actually produced.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::{AsFd, AsRawFd};
use std::time::{SystemTime, UNIX_EPOCH};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::{OverlayBackend, OverlayFrame, PlatformError, PlatformResult};

fn we<E: std::fmt::Display>(error: E) -> PlatformError {
    PlatformError::Backend(error.to_string())
}

struct ShmBuffer {
    buffer: wl_buffer::WlBuffer,
    pool: wl_shm_pool::WlShmPool,
    file: File,
    pointer: *mut u8,
    len: usize,
    width: u32,
    height: u32,
}

impl ShmBuffer {
    fn create(
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<WaylandState>,
        width: u32,
        height: u32,
    ) -> io::Result<Self> {
        let len = (width as usize) * (height as usize) * 4;
        let file = create_shm_file(len)?;
        let pool = shm.create_pool(file.as_fd(), len as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            (width * 4) as i32,
            wl_shm::Format::Argb8888,
            qh,
            (),
        );
        let pointer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if pointer == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            buffer,
            pool,
            file,
            pointer: pointer.cast::<u8>(),
            len,
            width,
            height,
        })
    }

    fn write(&mut self, frame: &OverlayFrame) {
        let bytes = self.len.min(frame.bgra_premultiplied.len());
        unsafe {
            std::ptr::copy_nonoverlapping(frame.bgra_premultiplied.as_ptr(), self.pointer, bytes);
        }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.pointer.cast(), self.len);
        }
        self.buffer.destroy();
        self.pool.destroy();
        let _ = &self.file;
    }
}

struct WaylandState {
    configured: bool,
    configured_size: Option<(u32, u32)>,
    closed: bool,
    visible: bool,
    released: bool,
    buffer: Option<ShmBuffer>,
}

impl WaylandState {
    fn new() -> Self {
        Self {
            configured: false,
            configured_size: None,
            closed: false,
            visible: false,
            released: true,
            buffer: None,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_compositor::WlCompositor,
        _event: wl_compositor::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm::WlShm,
        _event: wl_shm::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm_pool::WlShmPool,
        _event: wl_shm_pool::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _proxy: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.released = true;
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_surface::WlSurface,
        _event: wl_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_region::WlRegion, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_region::WlRegion,
        _event: wl_region::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for WaylandState {
    fn event(
        _state: &mut Self,
        _proxy: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _event: zwlr_layer_shell_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for WaylandState {
    fn event(
        state: &mut Self,
        proxy: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                proxy.ack_configure(serial);
                state.configured = true;
                if width > 0 && height > 0 {
                    state.configured_size = Some((width, height));
                }
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

pub struct WaylandOverlay {
    connection: Connection,
    queue: EventQueue<WaylandState>,
    state: WaylandState,
    qh: QueueHandle<WaylandState>,
    shm: wl_shm::WlShm,
    surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
}

impl WaylandOverlay {
    pub fn new() -> PlatformResult<Self> {
        let connection = Connection::connect_to_env().map_err(we)?;
        let (globals, mut queue) = registry_queue_init::<WaylandState>(&connection).map_err(we)?;
        let qh = queue.handle();

        let compositor: wl_compositor::WlCompositor = globals
            .bind(&qh, 4..=6, ())
            .map_err(|_| PlatformError::Unsupported("wl_compositor is unavailable".to_string()))?;
        let shm: wl_shm::WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|_| PlatformError::Unsupported("wl_shm is unavailable".to_string()))?;
        let layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1 =
            globals.bind(&qh, 1..=4, ()).map_err(|_| {
                PlatformError::Unsupported(
                    "zwlr_layer_shell_v1 is not supported by this compositor".to_string(),
                )
            })?;

        let surface = compositor.create_surface(&qh, ());
        let region = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&region));

        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            None,
            zwlr_layer_shell_v1::Layer::Overlay,
            "x-hair".to_string(),
            &qh,
            (),
        );
        layer_surface.set_anchor(zwlr_layer_surface_v1::Anchor::empty());
        layer_surface.set_size(128, 128);
        layer_surface.set_exclusive_zone(-1);
        layer_surface
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
        surface.commit();
        region.destroy();

        let mut state = WaylandState::new();
        queue.roundtrip(&mut state).map_err(we)?;
        connection.flush().map_err(we)?;

        Ok(Self {
            connection,
            queue,
            state,
            qh,
            shm,
            surface,
            layer_surface,
        })
    }

    fn present(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        if frame.bgra_premultiplied.len() != (frame.width * frame.height * 4) as usize {
            return Err(PlatformError::Backend(
                "frame buffer size does not match its dimensions".to_string(),
            ));
        }
        let width = frame.width.clamp(16, 256);
        let height = frame.height.clamp(16, 256);

        if !self.state.configured {
            self.queue.roundtrip(&mut self.state).map_err(we)?;
        }

        let needs_resize = self
            .state
            .buffer
            .as_ref()
            .is_none_or(|buffer| buffer.width != width || buffer.height != height);
        if needs_resize {
            self.state.buffer = None;
            self.state.released = true;
            let buffer = ShmBuffer::create(&self.shm, &self.qh, width, height)
                .map_err(|error| PlatformError::Backend(error.to_string()))?;
            self.state.buffer = Some(buffer);
            self.layer_surface.set_size(width, height);
            self.surface.commit();
            self.queue.roundtrip(&mut self.state).map_err(we)?;
        }

        let Some(buffer) = self.state.buffer.as_mut() else {
            return Err(PlatformError::Backend("no Wayland buffer".to_string()));
        };
        buffer.write(frame);
        let buffer_proxy = buffer.buffer.clone();

        self.state.released = false;
        self.surface.attach(Some(&buffer_proxy), 0, 0);
        self.surface.damage(0, 0, width as i32, height as i32);
        self.surface.commit();
        self.connection.flush().map_err(we)?;
        self.queue.roundtrip(&mut self.state).map_err(we)?;
        self.state.visible = true;
        Ok(())
    }
}

fn create_shm_file(len: usize) -> io::Result<File> {
    let directory = std::env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos())
        .unwrap_or(0);
    for attempt in 0..64 {
        let path = directory.join(format!(
            "xhair-shm-{}-{nanos}-{attempt}",
            std::process::id()
        ));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => {
                file.set_len(len as u64)?;
                let _ = fs::remove_file(&path);
                return Ok(file);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not create a unique wl_shm backing file",
    ))
}

impl OverlayBackend for WaylandOverlay {
    fn show(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.present(frame)
    }

    fn update(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.present(frame)
    }

    fn hide(&mut self) -> PlatformResult<()> {
        self.surface.attach(None, 0, 0);
        self.surface.commit();
        self.connection.flush().map_err(we)?;
        self.state.visible = false;
        Ok(())
    }

    fn is_visible(&self) -> bool {
        self.state.visible && !self.state.closed
    }

    fn set_keep_above(&mut self, _enabled: bool) -> PlatformResult<()> {
        // Layer::Overlay already sits above normal and fullscreen game windows.
        Ok(())
    }
}

impl Drop for WaylandOverlay {
    fn drop(&mut self) {
        self.state.buffer = None;
        self.layer_surface.destroy();
        self.surface.destroy();
        let _ = self.connection.flush();
    }
}
