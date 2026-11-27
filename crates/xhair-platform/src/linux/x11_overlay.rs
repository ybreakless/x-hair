//! X11 overlay: a 32-bit ARGB override-redirect window with an empty XFixes
//! input shape, so every click lands on the game underneath.

use x11rb::connection::Connection;
use x11rb::protocol::shape::SK;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{
    AtomEnum, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux,
    EventMask, Gcontext, ImageFormat, PropMode, VisualClass, Visualid, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::{OverlayBackend, OverlayFrame, PlatformError, PlatformResult};

fn be<E: std::fmt::Display>(error: E) -> PlatformError {
    PlatformError::Backend(error.to_string())
}

pub struct X11Overlay {
    conn: RustConnection,
    screen_num: usize,
    window: Window,
    gc: Gcontext,
    depth: u8,
    width: u32,
    height: u32,
    offset_x: i32,
    offset_y: i32,
    visible: bool,
}

impl X11Overlay {
    pub fn new() -> PlatformResult<Self> {
        if std::env::var_os("DISPLAY").is_none() {
            return Err(PlatformError::Unsupported("DISPLAY is not set".to_string()));
        }
        let (conn, screen_num) = x11rb::connect(None).map_err(be)?;
        let screen = &conn.setup().roots[screen_num];

        let (depth, visual) = find_argb_visual(screen).ok_or_else(|| {
            PlatformError::Unsupported(
                "the X11 server has no 32-bit TrueColor ARGB visual".to_string(),
            )
        })?;

        let colormap = conn.generate_id().map_err(be)?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)
            .map_err(be)?;

        let aux = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(colormap)
            .override_redirect(1)
            .event_mask(EventMask::EXPOSURE);
        let window = conn.generate_id().map_err(be)?;
        conn.create_window(
            depth,
            window,
            screen.root,
            0,
            0,
            16,
            16,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )
        .map_err(be)?;

        let window_type = conn
            .intern_atom(false, b"_NET_WM_WINDOW_TYPE")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        let dock = conn
            .intern_atom(false, b"_NET_WM_WINDOW_TYPE_DOCK")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            window_type,
            AtomEnum::ATOM,
            &[dock],
        )
        .map_err(be)?;

        let state = conn
            .intern_atom(false, b"_NET_WM_STATE")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        let above = conn
            .intern_atom(false, b"_NET_WM_STATE_ABOVE")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        conn.change_property32(PropMode::REPLACE, window, state, AtomEnum::ATOM, &[above])
            .map_err(be)?;

        let region = conn.generate_id().map_err(be)?;
        conn.xfixes_create_region(region, &[]).map_err(be)?;
        conn.xfixes_set_window_shape_region(window, SK::INPUT, 0, 0, region)
            .map_err(be)?;
        conn.xfixes_destroy_region(region).map_err(be)?;

        let gc = conn.generate_id().map_err(be)?;
        conn.create_gc(gc, window, &CreateGCAux::new())
            .map_err(be)?;
        conn.flush().map_err(be)?;

        Ok(Self {
            conn,
            screen_num,
            window,
            gc,
            depth,
            width: 16,
            height: 16,
            offset_x: 0,
            offset_y: 0,
            visible: false,
        })
    }

    fn present(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        if frame.bgra_premultiplied.len() != (frame.width * frame.height * 4) as usize {
            return Err(PlatformError::Backend(
                "frame buffer size does not match its dimensions".to_string(),
            ));
        }
        self.offset_x = frame.offset_x;
        self.offset_y = frame.offset_y;
        if self.width != frame.width || self.height != frame.height {
            self.resize(frame.width, frame.height)?;
        }
        self.conn
            .put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                frame.width as u16,
                frame.height as u16,
                0,
                0,
                0,
                self.depth,
                &frame.bgra_premultiplied,
            )
            .map_err(be)?;
        self.conn.flush().map_err(be)?;
        Ok(())
    }

    fn resize(&mut self, width: u32, height: u32) -> PlatformResult<()> {
        let screen = &self.conn.setup().roots[self.screen_num];
        let width = width.clamp(16, 256);
        let height = height.clamp(16, 256);
        let x = ((screen.width_in_pixels as i32 - width as i32) / 2 + self.offset_x)
            .clamp(i16::MIN as i32, i16::MAX as i32);
        let y = ((screen.height_in_pixels as i32 - height as i32) / 2 + self.offset_y)
            .clamp(i16::MIN as i32, i16::MAX as i32);
        self.conn
            .configure_window(
                self.window,
                &ConfigureWindowAux::new()
                    .x(x)
                    .y(y)
                    .width(width)
                    .height(height),
            )
            .map_err(be)?;
        self.width = width;
        self.height = height;
        self.conn.flush().map_err(be)?;
        Ok(())
    }
}

fn find_argb_visual(screen: &x11rb::protocol::xproto::Screen) -> Option<(u8, Visualid)> {
    for depth in &screen.allowed_depths {
        if depth.depth != 32 {
            continue;
        }
        for visual in &depth.visuals {
            if visual.class == VisualClass::TRUE_COLOR {
                return Some((32, visual.visual_id));
            }
        }
    }
    None
}

impl OverlayBackend for X11Overlay {
    fn show(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.present(frame)?;
        if !self.visible {
            self.conn.map_window(self.window).map_err(be)?;
            self.conn.flush().map_err(be)?;
            self.visible = true;
        }
        Ok(())
    }

    fn update(&mut self, frame: &OverlayFrame) -> PlatformResult<()> {
        self.present(frame)
    }

    fn hide(&mut self) -> PlatformResult<()> {
        self.conn.unmap_window(self.window).map_err(be)?;
        self.conn.flush().map_err(be)?;
        self.visible = false;
        Ok(())
    }

    fn is_visible(&self) -> bool {
        self.visible
    }

    fn set_keep_above(&mut self, enabled: bool) -> PlatformResult<()> {
        let state = self
            .conn
            .intern_atom(false, b"_NET_WM_STATE")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        let above = self
            .conn
            .intern_atom(false, b"_NET_WM_STATE_ABOVE")
            .map_err(be)?
            .reply()
            .map_err(be)?
            .atom;
        if enabled {
            self.conn
                .change_property32(
                    PropMode::REPLACE,
                    self.window,
                    state,
                    AtomEnum::ATOM,
                    &[above],
                )
                .map_err(be)?;
        } else {
            self.conn.delete_property(self.window, state).map_err(be)?;
        }
        self.conn.flush().map_err(be)?;
        Ok(())
    }
}

impl Drop for X11Overlay {
    fn drop(&mut self) {
        let _ = self.conn.unmap_window(self.window);
        let _ = self.conn.free_gc(self.gc);
        let _ = self.conn.destroy_window(self.window);
        let _ = self.conn.flush();
    }
}
