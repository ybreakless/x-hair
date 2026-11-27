//! System tray construction and the platform event loop that keeps it alive.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossbeam_channel::{unbounded, Receiver, Sender};
use muda::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{TrayIcon, TrayIconBuilder};
use xhair_core::XHairConfig;

use crate::daemon::{self, Event, TrayCommand, TrayState};
use crate::{icon, library};

pub const TOGGLE_ID: &str = "xhair.toggle";
pub const STUDIO_ID: &str = "xhair.studio";
pub const SYNC_ID: &str = "xhair.sync";
pub const KEEP_ID: &str = "xhair.keep";
pub const START_ID: &str = "xhair.start";
pub const QUIT_ID: &str = "xhair.quit";
pub const PROFILE_PREFIX: &str = "xhair.profile:";
pub const PRESET_PREFIX: &str = "xhair.preset:";

struct Handles {
    toggle: CheckMenuItem,
    keep: CheckMenuItem,
    start: CheckMenuItem,
    profiles: Vec<(String, CheckMenuItem)>,
}

fn parse(id: &str) -> Option<TrayCommand> {
    match id {
        TOGGLE_ID => Some(TrayCommand::Toggle),
        STUDIO_ID => Some(TrayCommand::OpenStudio),
        SYNC_ID => Some(TrayCommand::SyncCommunity),

        QUIT_ID => Some(TrayCommand::Quit),
        other if other.starts_with(PROFILE_PREFIX) => Some(TrayCommand::SetProfile(
            other[PROFILE_PREFIX.len()..].to_string(),
        )),
        other if other.starts_with(PRESET_PREFIX) => Some(TrayCommand::SetPreset(
            other[PRESET_PREFIX.len()..].to_string(),
        )),
        _ => None,
    }
}

fn build_menu(config: &XHairConfig) -> Result<(Menu, Handles), String> {
    let menu = Menu::new();

    let toggle = CheckMenuItem::with_id(
        TOGGLE_ID,
        "Toggle Overlay",
        true,
        config.overlay_visible,
        None,
    );
    let studio = MenuItem::with_id(STUDIO_ID, "Open X-Hair Studio…", true, None);
    let sync = MenuItem::with_id(SYNC_ID, "Sync Community Hub", true, None);

    let mut profile_items = Vec::new();
    let profiles = Submenu::new("Active Profile", true);
    for profile in &config.profiles {
        let id = format!("{PROFILE_PREFIX}{}", profile.name);
        let item = CheckMenuItem::with_id(
            id,
            &profile.name,
            true,
            profile.name == config.active_profile,
            None,
        );
        profiles.append(&item).map_err(|error| error.to_string())?;
        profile_items.push((profile.name.clone(), item));
    }

    let mut preset_items: Vec<String> = config.favorites.clone();
    preset_items.extend(config.recent.iter().cloned());
    preset_items.dedup();
    let presets = Submenu::new("Quick Presets", true);
    let (catalog, _) = library::load();
    let mut preset_count = 0;
    for id in &preset_items {
        let Some(spec) = catalog.get(id) else {
            continue;
        };
        let item = MenuItem::with_id(
            format!("{PRESET_PREFIX}{}", spec.id),
            &spec.name,
            true,
            None,
        );
        presets.append(&item).map_err(|error| error.to_string())?;
        preset_count += 1;
    }
    if preset_count == 0 {
        let placeholder = MenuItem::with_id(
            "xhair.preset.placeholder",
            "Favorite a crosshair to see it here",
            false,
            None,
        );
        presets
            .append(&placeholder)
            .map_err(|error| error.to_string())?;
    }

    let keep = CheckMenuItem::with_id(
        KEEP_ID,
        "Keep Above Fullscreen",
        true,
        config.keep_above_fullscreen,
        None,
    );
    let start = CheckMenuItem::with_id(START_ID, "Start With OS", true, config.start_with_os, None);
    let quit = MenuItem::with_id(QUIT_ID, "Quit X-Hair", true, None);

    let separator = PredefinedMenuItem::separator();
    let separator2 = PredefinedMenuItem::separator();
    let separator3 = PredefinedMenuItem::separator();

    menu.append_items(&[
        &toggle,
        &studio,
        &separator,
        &profiles,
        &presets,
        &separator2,
        &keep,
        &start,
        &sync,
        &separator3,
        &quit,
    ])
    .map_err(|error| error.to_string())?;

    Ok((
        menu,
        Handles {
            toggle,
            keep,
            start,
            profiles: profile_items,
        },
    ))
}

fn build_tray(config: &XHairConfig) -> Result<(TrayIcon, Handles), String> {
    let (menu, handles) = build_menu(config)?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("X-Hair — crosshair overlay")
        .with_icon(icon::tray_icon())
        .build()
        .map_err(|error| error.to_string())?;
    Ok((tray, handles))
}

fn install_menu_handler(tx: Sender<Event>) {
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let id = event.id().0.clone();
        // Check menu items only report "clicked"; the daemon owns the actual
        // state, so toggles must invert the current value rather than trust
        // the menu item's local check flag.
        let command = match id.as_str() {
            KEEP_ID => Some(TrayCommand::ToggleKeepAbove),
            START_ID => Some(TrayCommand::ToggleStartWithOs),
            _ => parse(&id),
        };
        if let Some(command) = command {
            let _ = tx.send(Event::Tray(command));
        }
    }));
}

fn apply_state(handles: &Handles, tray: &TrayIcon, state: &TrayState) {
    handles.toggle.set_checked(state.visible);
    handles.keep.set_checked(state.keep_above);
    handles.start.set_checked(state.start_with_os);
    for (name, item) in &handles.profiles {
        item.set_checked(name == &state.active_profile);
    }
    let _ = tray.set_tooltip(Some(&state.tooltip));
}

/// Run the tray on the main thread and the daemon core on a worker thread.
pub fn run() -> Result<(), String> {
    let (event_tx, event_rx) = unbounded();
    let (tray_tx, tray_rx) = unbounded();
    let quit = Arc::new(AtomicBool::new(false));

    let core = daemon::start_with_receiver(event_rx, tray_tx, Arc::clone(&quit));
    let result = platform_loop(event_tx, tray_rx, quit);
    let _ = core.join();
    result
}

#[cfg(target_os = "linux")]
fn platform_loop(
    event_tx: Sender<Event>,
    tray_rx: Receiver<TrayState>,
    quit: Arc<AtomicBool>,
) -> Result<(), String> {
    gtk::init().map_err(|error| format!("GTK could not start: {error}"))?;
    install_menu_handler(event_tx);
    let config = XHairConfig::load().unwrap_or_default();
    let (tray, handles) = build_tray(&config)?;

    let mut last: Option<TrayState> = None;
    gtk::glib::timeout_add_local(Duration::from_millis(100), move || {
        while let Ok(state) = tray_rx.try_recv() {
            last = Some(state);
        }
        if let Some(state) = &last {
            apply_state(&handles, &tray, state);
            if !state.running || quit.load(Ordering::Relaxed) {
                gtk::main_quit();
                return gtk::glib::ControlFlow::Break;
            }
        }
        gtk::glib::ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}

#[cfg(target_os = "windows")]
fn platform_loop(
    event_tx: Sender<Event>,
    tray_rx: Receiver<TrayState>,
    quit: Arc<AtomicBool>,
) -> Result<(), String> {
    install_menu_handler(event_tx);
    let config = XHairConfig::load().unwrap_or_default();
    let (tray, handles) = build_tray(&config)?;
    let mut last: Option<TrayState> = None;
    loop {
        pump_messages();
        while let Ok(state) = tray_rx.try_recv() {
            last = Some(state);
        }
        if let Some(state) = &last {
            apply_state(&handles, &tray, state);
            if !state.running || quit.load(Ordering::Relaxed) {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn pump_messages() {
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn platform_loop(
    _event_tx: Sender<Event>,
    _tray_rx: Receiver<TrayState>,
    _quit: Arc<AtomicBool>,
) -> Result<(), String> {
    Err("the tray is only implemented on Linux and Windows".to_string())
}
