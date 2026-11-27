//! Background daemon: tray, passive input, weapon-slot FSM and overlay.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::{unbounded, Receiver, RecvTimeoutError, Sender};
use xhair_core::{
    profile_for_process, AdsBehavior, CrosshairSpec, FireBehavior, KeyCode, Modifier, Trigger,
    XHairConfig,
};
use xhair_platform::{
    create_input_listener, create_overlay, create_window_watcher, InputEvent, OverlayBackend,
    OverlayFrame, WindowEvent,
};
use xhair_render::{render_with, to_bgra_premultiplied, RenderContext};

use crate::{autostart, library};

#[derive(Debug, Clone)]
pub enum TrayCommand {
    Toggle,
    SetProfile(String),
    SetPreset(String),
    SetKeepAbove(bool),
    SetStartWithOs(bool),
    ToggleKeepAbove,
    ToggleStartWithOs,
    OpenStudio,
    SyncCommunity,
    Quit,
}

#[derive(Debug, Clone)]
pub enum Event {
    Input(InputEvent),
    Window(WindowEvent),
    Tray(TrayCommand),
}

/// Snapshot used by the tray loop to keep check marks and the tooltip in sync.
#[derive(Debug, Clone)]
pub struct TrayState {
    pub visible: bool,
    pub keep_above: bool,
    pub start_with_os: bool,
    pub running: bool,
    pub tooltip: String,
    pub active_profile: String,
}

struct State {
    config: XHairConfig,
    config_path: PathBuf,
    last_config_mtime: Option<SystemTime>,
    library: BTreeMap<String, CrosshairSpec>,
    library_errors: Vec<String>,
    current_id: String,
    slot_hidden: bool,
    ads_hidden: bool,
    ads_restore: Option<String>,
    matched_profile: Option<String>,
    pressed: BTreeSet<String>,
    modifiers: Modifiers,
    fire_active: bool,
    bloom: f32,
    bloom_target: f32,
    flash_until: Option<Instant>,
    last_frame: Option<(u32, u32, i32, i32, Vec<u8>)>,
    last_tray: Option<TrayState>,
    running: bool,
    permission_hint_shown: bool,
}

#[derive(Default)]
struct Modifiers {
    alt: bool,
    shift: bool,
    control: bool,
    super_key: bool,
}

impl Modifiers {
    fn set(&mut self, name: &str, down: bool) -> bool {
        match name {
            "Alt" => self.alt = down,
            "Shift" => self.shift = down,
            "Control" => self.control = down,
            "Super" => self.super_key = down,
            _ => return false,
        }
        true
    }

    fn has(&self, modifier: Modifier) -> bool {
        match modifier {
            Modifier::Alt => self.alt,
            Modifier::Shift => self.shift,
            Modifier::Ctrl => self.control,
            Modifier::Super => self.super_key,
        }
    }
}

enum Action {
    Toggle,
    ShowCrosshair(String),
    HideSlot,
    AdsDown,
    AdsUp,
    FireDown,
    FireUp,
}

impl State {
    fn new() -> Self {
        let config_path = xhair_core::config_path();
        let config = match XHairConfig::load_from(&config_path) {
            Ok(config) => config,
            Err(error) => {
                eprintln!("x-hair: config could not be loaded, using defaults: {error}");
                XHairConfig::default()
            }
        };
        let last_config_mtime = fs_modified(&config_path);
        let (library, library_errors) = library::load();
        for error in &library_errors {
            eprintln!("x-hair: skipping crosshair: {error}");
        }
        let mut state = Self {
            config,
            config_path,
            last_config_mtime,
            library,
            library_errors,
            current_id: String::new(),
            slot_hidden: false,
            ads_hidden: false,
            ads_restore: None,
            matched_profile: None,
            pressed: BTreeSet::new(),
            modifiers: Modifiers::default(),
            fire_active: false,
            bloom: 0.0,
            bloom_target: 0.0,
            flash_until: None,
            last_frame: None,
            last_tray: None,
            running: true,
            permission_hint_shown: false,
        };
        state.reconcile_crosshair();
        state
    }

    fn profile_name(&self) -> String {
        if let Some(matched) = &self.matched_profile {
            if self.config.profiles.iter().any(|p| &p.name == matched) {
                return matched.clone();
            }
        }
        if self
            .config
            .profiles
            .iter()
            .any(|p| p.name == self.config.active_profile)
        {
            self.config.active_profile.clone()
        } else {
            self.config
                .profiles
                .first()
                .map(|p| p.name.clone())
                .unwrap_or_default()
        }
    }

    fn profile(&self) -> xhair_core::GameProfile {
        let name = self.profile_name();
        self.config
            .profiles
            .iter()
            .find(|profile| profile.name == name)
            .cloned()
            .or_else(|| self.config.profiles.first().cloned())
            .unwrap_or_default()
    }

    fn reconcile_crosshair(&mut self) {
        if !self.library.contains_key(&self.current_id) {
            let fallback = self
                .library
                .contains_key(&self.config.last_crosshair)
                .then(|| self.config.last_crosshair.clone())
                .or_else(|| self.library.keys().next().cloned())
                .unwrap_or_default();
            self.current_id = fallback;
        }
        if !self.library.contains_key(&self.config.last_crosshair) {
            self.config.last_crosshair = self.current_id.clone();
        }
    }

    fn set_crosshair(&mut self, id: String) {
        if self.library.contains_key(&id) {
            self.current_id = id;
            self.slot_hidden = false;
            self.config.last_crosshair = self.current_id.clone();
            self.config.push_recent(&self.current_id);
            self.save_config();
        }
    }

    fn save_config(&mut self) {
        match self.config.save_to(&self.config_path) {
            Ok(()) => self.last_config_mtime = fs_modified(&self.config_path),
            Err(error) => eprintln!("x-hair: could not save config: {error}"),
        }
    }

    fn handle_input(&mut self, event: InputEvent) {
        let profile = self.profile();
        let mut actions = Vec::new();

        match event {
            InputEvent::KeyDown(key) => {
                if self.modifiers.set(key.as_str(), true) {
                    return;
                }
                if !self.pressed.insert(key.0.clone()) {
                    return;
                }
                if self.hotkey_matches(&profile, &key) {
                    actions.push(Action::Toggle);
                }
                if let Some(binding) = profile.binding_for(&Trigger::Key(key.clone())) {
                    actions.push(slot_action(binding));
                }
            }
            InputEvent::KeyUp(key) => {
                self.modifiers.set(key.as_str(), false);
                self.pressed.remove(&key.0);
            }
            InputEvent::MouseDown(button) => {
                let mouse = &profile.mouse_trigger;
                if button == mouse.ads_button {
                    actions.push(Action::AdsDown);
                }
                if button == mouse.fire_button {
                    actions.push(Action::FireDown);
                }
                if let Some(binding) = profile.binding_for(&Trigger::Mouse(button)) {
                    actions.push(slot_action(binding));
                }
            }
            InputEvent::MouseUp(button) => {
                let mouse = &profile.mouse_trigger;
                if button == mouse.ads_button {
                    actions.push(Action::AdsUp);
                }
                if button == mouse.fire_button {
                    actions.push(Action::FireUp);
                }
            }
            InputEvent::Wheel(delta) => {
                let trigger = if delta >= 0 {
                    Trigger::WheelUp
                } else {
                    Trigger::WheelDown
                };
                if let Some(binding) = profile.binding_for(&trigger) {
                    actions.push(slot_action(binding));
                }
            }
        }

        for action in actions {
            match action {
                Action::Toggle => self.config.overlay_visible = !self.config.overlay_visible,
                Action::ShowCrosshair(id) => self.set_crosshair(id),
                Action::HideSlot => self.slot_hidden = true,
                Action::AdsDown => match profile.ads_behavior.clone() {
                    AdsBehavior::HideOnHold => self.ads_hidden = true,
                    AdsBehavior::SwitchCrosshair(id) => {
                        if self.library.contains_key(&id) {
                            self.ads_restore = Some(self.current_id.clone());
                            self.current_id = id;
                        }
                    }
                    AdsBehavior::None => {}
                },
                Action::AdsUp => {
                    self.ads_hidden = false;
                    if let Some(restore) = self.ads_restore.take() {
                        if self.library.contains_key(&restore) {
                            self.current_id = restore;
                        }
                    }
                }
                Action::FireDown => {
                    self.fire_active = true;
                    match &profile.fire_behavior {
                        FireBehavior::Bloom => self.bloom_target = 1.0,
                        FireBehavior::FlashColor(_) => {
                            self.flash_until = Some(Instant::now() + Duration::from_millis(70));
                        }
                        FireBehavior::HideTopArm | FireBehavior::None => {}
                    }
                }
                Action::FireUp => {
                    self.fire_active = false;
                    self.bloom_target = 0.0;
                }
            }
        }

        if matches!(self.profile().fire_behavior, FireBehavior::Bloom) && self.fire_active {
            self.bloom_target = 1.0;
        }
    }

    fn hotkey_matches(&self, profile: &xhair_core::GameProfile, key: &KeyCode) -> bool {
        let hotkey = &profile.master_toggle_hotkey;
        hotkey.key == *key
            && hotkey
                .modifiers
                .iter()
                .all(|modifier| self.modifiers.has(*modifier))
            && hotkey.modifiers.len() == self.active_modifier_count()
    }

    fn active_modifier_count(&self) -> usize {
        [
            self.modifiers.alt,
            self.modifiers.shift,
            self.modifiers.control,
            self.modifiers.super_key,
        ]
        .into_iter()
        .filter(|active| *active)
        .count()
    }

    fn handle_window(&mut self, event: WindowEvent) {
        let previous = self.profile_name();
        self.matched_profile = event
            .process
            .as_deref()
            .and_then(|process| profile_for_process(&self.config.profiles, process))
            .map(|profile| profile.name.clone());
        if self.profile_name() != previous {
            let profile = self.profile();
            if self.library.contains_key(&profile.default_crosshair_id) {
                self.current_id = profile.default_crosshair_id.clone();
            }
            self.slot_hidden = false;
            self.ads_hidden = false;
            self.ads_restore = None;
        }
    }

    fn handle_tray(&mut self, command: TrayCommand, overlay: &mut Option<Box<dyn OverlayBackend>>) {
        let command = match command {
            TrayCommand::ToggleKeepAbove => {
                TrayCommand::SetKeepAbove(!self.config.keep_above_fullscreen)
            }
            TrayCommand::ToggleStartWithOs => {
                TrayCommand::SetStartWithOs(!self.config.start_with_os)
            }
            other => other,
        };
        match command {
            TrayCommand::Toggle => {
                self.config.overlay_visible = !self.config.overlay_visible;
                self.save_config();
            }
            TrayCommand::SetProfile(name) => {
                if self
                    .config
                    .profiles
                    .iter()
                    .any(|profile| profile.name == name)
                {
                    self.config.active_profile = name;
                    self.matched_profile = None;
                    let profile = self.profile();
                    if self.library.contains_key(&profile.default_crosshair_id) {
                        self.current_id = profile.default_crosshair_id.clone();
                    }
                    self.slot_hidden = false;
                    self.save_config();
                }
            }
            TrayCommand::SetPreset(id) => self.set_crosshair(id),
            TrayCommand::SetKeepAbove(enabled) => {
                self.config.keep_above_fullscreen = enabled;
                if let Some(overlay) = overlay.as_mut() {
                    if let Err(error) = overlay.set_keep_above(enabled) {
                        eprintln!("x-hair: could not update z-order: {error}");
                    }
                }
                self.save_config();
            }
            TrayCommand::SetStartWithOs(enabled) => match autostart::set_enabled(enabled) {
                Ok(()) => {
                    self.config.start_with_os = enabled;
                    self.save_config();
                }
                Err(error) => eprintln!("x-hair: could not update autostart: {error}"),
            },
            TrayCommand::OpenStudio => spawn_studio(false),
            TrayCommand::SyncCommunity => {
                std::thread::spawn(|| match xhair_community::sync_default() {
                    Ok(outcome) => eprintln!(
                        "x-hair: community catalog refreshed ({} entries{})",
                        outcome.catalog.entries.len(),
                        if outcome.from_cache {
                            ", offline cache"
                        } else {
                            ""
                        }
                    ),
                    Err(error) => eprintln!("x-hair: community sync failed: {error}"),
                });
            }
            TrayCommand::Quit => self.running = false,
            TrayCommand::ToggleKeepAbove | TrayCommand::ToggleStartWithOs => {}
        }
    }

    fn maybe_reload(&mut self) {
        let Some(mtime) = fs_modified(&self.config_path) else {
            return;
        };
        if Some(mtime) == self.last_config_mtime {
            return;
        }
        match XHairConfig::load_from(&self.config_path) {
            Ok(config) => {
                self.config = config;
                self.last_config_mtime = Some(mtime);
                let (library, errors) = library::load();
                self.library = library;
                self.library_errors = errors;
                for error in &self.library_errors {
                    eprintln!("x-hair: skipping crosshair: {error}");
                }
                self.reconcile_crosshair();
            }
            Err(error) => {
                eprintln!("x-hair: ignoring invalid config update: {error}");
                self.last_config_mtime = Some(mtime);
            }
        }
    }

    fn tick(&mut self) {
        let bloom_enabled = matches!(self.profile().fire_behavior, FireBehavior::Bloom);
        if bloom_enabled {
            let delta = self.bloom_target - self.bloom;
            if delta.abs() > 0.002 {
                self.bloom += delta * 0.35;
            } else if self.bloom != self.bloom_target {
                self.bloom = self.bloom_target;
            }
        } else {
            self.bloom = 0.0;
        }
        if self
            .flash_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.flash_until = None;
        }
    }

    fn paint(&mut self, overlay: &mut Option<Box<dyn OverlayBackend>>) {
        let profile = self.profile();
        let visible = self.config.overlay_visible && !self.slot_hidden && !self.ads_hidden;
        if !visible {
            if let Some(overlay) = overlay.as_mut() {
                if overlay.is_visible() {
                    if let Err(error) = overlay.hide() {
                        eprintln!("x-hair: overlay hide failed: {error}");
                    }
                }
            }
            self.last_frame = None;
            self.publish_tray("X-Hair — hidden");
            return;
        }

        let Some(spec) = self.library.get(&self.current_id).cloned() else {
            return;
        };
        let ctx = RenderContext {
            on_fire: self.fire_active && matches!(profile.fire_behavior, FireBehavior::HideTopArm),
            bloom: self.bloom.clamp(0.0, 1.0),
            flash: match profile.fire_behavior {
                FireBehavior::FlashColor(color) if self.flash_until.is_some() => Some(color),
                _ => None,
            },
        };
        let pixmap = render_with(&spec, ctx);
        let width = pixmap.width();
        let height = pixmap.height();
        let bgra = to_bgra_premultiplied(&pixmap);
        let signature = (width, height, spec.offset_x, spec.offset_y);
        if let Some((last_w, last_h, last_x, last_y, last_bytes)) = &self.last_frame {
            if (*last_w, *last_h, *last_x, *last_y) == signature && last_bytes == &bgra {
                return;
            }
        }

        let frame = OverlayFrame::new(width, height, spec.offset_x, spec.offset_y, bgra.clone());
        if let Some(overlay) = overlay.as_mut() {
            let result = if overlay.is_visible() {
                overlay.update(&frame)
            } else {
                overlay.show(&frame)
            };
            if let Err(error) = result {
                eprintln!("x-hair: overlay paint failed: {error}");
            }
        }
        self.last_frame = Some((signature.0, signature.1, signature.2, signature.3, bgra));
        self.publish_tray(&format!("X-Hair — {}", spec.name));
    }

    fn publish_tray(&mut self, tooltip: &str) {
        let state = TrayState {
            visible: self.config.overlay_visible,
            keep_above: self.config.keep_above_fullscreen,
            start_with_os: self.config.start_with_os,
            running: self.running,
            tooltip: tooltip.to_string(),
            active_profile: self.profile_name(),
        };
        if self.last_tray.as_ref().is_some_and(|last| {
            last.visible == state.visible
                && last.keep_above == state.keep_above
                && last.start_with_os == state.start_with_os
                && last.running == state.running
                && last.tooltip == state.tooltip
                && last.active_profile == state.active_profile
        }) {
            return;
        }
        self.last_tray = Some(state);
    }
}

fn slot_action(binding: &xhair_core::SlotBinding) -> Action {
    match &binding.crosshair_id {
        Some(id) if binding.mode == xhair_core::BindingMode::Switch => {
            Action::ShowCrosshair(id.clone())
        }
        _ => Action::HideSlot,
    }
}

fn fs_modified(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

fn forward_input(rx: Receiver<InputEvent>, tx: Sender<Event>) {
    for event in rx.iter() {
        if tx.send(Event::Input(event)).is_err() {
            break;
        }
    }
}

fn forward_window(rx: Receiver<WindowEvent>, tx: Sender<Event>) {
    for event in rx.iter() {
        if tx.send(Event::Window(event)).is_err() {
            break;
        }
    }
}

/// Start the daemon with a caller-provided event receiver.
pub fn start_with_receiver(
    event_rx: Receiver<Event>,
    tray_tx: Sender<TrayState>,
    quit: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("xhair-core".to_string())
        .spawn(move || run_core(event_rx, tray_tx, quit))
        .expect("spawn xhair core thread")
}

fn run_core(event_rx: Receiver<Event>, tray_tx: Sender<TrayState>, quit: Arc<AtomicBool>) {
    let mut state = State::new();
    if state.config.start_with_os && !autostart::is_enabled() {
        if let Err(error) = autostart::set_enabled(true) {
            eprintln!("x-hair: could not re-enable autostart: {error}");
        }
    }
    let (merged_tx, merged_rx) = unbounded::<Event>();

    let merge_event = {
        let merged = merged_tx.clone();
        std::thread::Builder::new()
            .name("xhair-event-merge".to_string())
            .spawn(move || {
                for event in event_rx.iter() {
                    if merged.send(event).is_err() {
                        break;
                    }
                }
            })
            .ok()
    };

    let (input_tx, input_rx) = unbounded();
    let mut input = create_input_listener();
    match input.start(input_tx) {
        Ok(()) => {}
        Err(error) => eprintln!("x-hair: global input unavailable: {error}"),
    }
    if let Some(hint) = input.permission_hint() {
        if state.config.notifications && !state.permission_hint_shown {
            eprintln!("x-hair: {hint}");
            state.permission_hint_shown = true;
        }
    }
    let input_forwarder = std::thread::Builder::new()
        .name("xhair-input-fwd".to_string())
        .spawn({
            let tx = merged_tx.clone();
            move || forward_input(input_rx, tx)
        })
        .ok();

    let (window_tx, window_rx) = unbounded();
    let mut watcher = create_window_watcher();
    if let Err(error) = watcher.start(window_tx) {
        eprintln!("x-hair: active-window detection unavailable: {error}");
    }
    let window_forwarder = std::thread::Builder::new()
        .name("xhair-window-fwd".to_string())
        .spawn({
            let tx = merged_tx.clone();
            move || forward_window(window_rx, tx)
        })
        .ok();

    let mut overlay = match create_overlay() {
        Ok(overlay) => Some(overlay),
        Err(error) => {
            eprintln!("x-hair: overlay unavailable: {error}");
            None
        }
    };
    if let Some(overlay) = overlay.as_mut() {
        if let Err(error) = overlay.set_keep_above(state.config.keep_above_fullscreen) {
            eprintln!("x-hair: could not set z-order: {error}");
        }
    }

    state.paint(&mut overlay);
    if let Some(snapshot) = state.last_tray.clone() {
        let _ = tray_tx.try_send(snapshot);
    }

    while state.running && !quit.load(Ordering::Relaxed) {
        match merged_rx.recv_timeout(Duration::from_millis(80)) {
            Ok(Event::Input(event)) => {
                state.handle_input(event);
                state.paint(&mut overlay);
                if let Some(snapshot) = state.last_tray.clone() {
                    let _ = tray_tx.try_send(snapshot);
                }
            }
            Ok(Event::Window(event)) => {
                state.handle_window(event);
                state.paint(&mut overlay);
                if let Some(snapshot) = state.last_tray.clone() {
                    let _ = tray_tx.try_send(snapshot);
                }
            }
            Ok(Event::Tray(command)) => {
                state.handle_tray(command, &mut overlay);
                state.paint(&mut overlay);
                if let Some(snapshot) = state.last_tray.clone() {
                    let _ = tray_tx.try_send(snapshot);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                state.maybe_reload();
                state.tick();
                state.paint(&mut overlay);
                if let Some(snapshot) = state.last_tray.clone() {
                    let _ = tray_tx.try_send(snapshot);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    if let Some(overlay) = overlay.as_mut() {
        let _ = overlay.hide();
    }
    state.save_config();
    quit.store(true, Ordering::Relaxed);
    input.stop();
    watcher.stop();
    drop(input_forwarder);
    drop(merge_event);
    drop(window_forwarder);
}

/// Launch the Studio as a separate process so all of its GPU/font memory is
/// reclaimed when the window closes.
pub fn spawn_studio(open_community: bool) {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("x-hair: could not locate the executable to open the Studio");
        return;
    };
    let mut command = std::process::Command::new(exe);
    command.arg("--studio");
    if open_community {
        command.arg("--community");
    }
    match command.spawn() {
        Ok(_) => {}
        Err(error) => eprintln!("x-hair: could not open the Studio: {error}"),
    }
}
