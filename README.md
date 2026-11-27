<p align="center">
  <img src="assets/x-hair-logo.svg" width="112" alt="X-Hair logo">
</p>

# X-Hair

**An ultra-lightweight, anti-cheat-safe, cross-platform crosshair overlay written in pure Rust.**

X-Hair draws a transparent, click-through overlay at the center of your screen. It ships with 100
hand-tuned professional and tactical reticles, per-game weapon-slot switching driven by OS-native
input events, a community catalog hosted entirely on GitHub, and a companion designer that is
spawned on demand and fully destroyed when closed.

No Electron. No WebView. No DLL injection. No game memory access. No hooks. No render loop.

```
      \\   //
       \\ //
        \X     X-Hair
        /X     crosshair overlay
       // \\
      //   \\
```

The project logo (`assets/x-hair-logo.svg`) and the tray icon are the same simple X mark.
The tray icon is generated at runtime as a transparent 32 px bitmap; there are no photographic
or third-party image assets in this repository.

---

## Why it is safe

X-Hair is engineered to be **anti-cheat safe by construction**:

| Concern | X-Hair behavior |
| --- | --- |
| Game memory | Never read or written |
| Process injection / DLL loading | Never performed |
| Graphics API hooks (D3D/Vulkan/OpenGL) | None |
| Overlay mechanism | OS-native transparent, click-through window |
| Weapon switching | OS-native passive input listeners (Raw Input / evdev) |
| Network | Only outbound HTTPS `GET` of the public community `index.json` |
| Telemetry | None |

Passive global input is read through documented Windows Raw Input (`RIDEV_INPUTSINK`) and Linux
`evdev`. On Linux, if the process cannot open `/dev/input/event*`, X-Hair keeps running in static
overlay mode and shows the exact one-line fix in the tray/studio notification area.

> Competitive integrity: crosshair overlays are permitted by many titles but not all. You are
> responsible for following each game's terms of service. X-Hair never interacts with the game.

---

## Install

### Windows 10 / 11

1. Download `x-hair-windows-x86_64.zip` from the Releases page and extract `x-hair.exe`.
2. Run it once. X-Hair starts in the system tray and shows your active crosshair.
3. Press **Alt + Shift + X** to toggle the overlay.

### Linux

Prebuilt Linux binaries are published as `x-hair-linux-x86_64.tar.gz`; you can also build from
source with the instructions below.

For global weapon-slot switching, give your user permission to read input devices:

```bash
sudo usermod -aG input "$USER"
# log out and back in (or reboot) for the group change to apply
```

Or install the provided udev rule instead of changing groups:

```bash
echo 'KERNEL=="event*", SUBSYSTEM=="input", MODE="0660", GROUP="input"' \
  | sudo tee /etc/udev/rules.d/70-x-hair.rules
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Without these permissions X-Hair still works: it simply stays on the static overlay and tells you
what to run.

Wayland is supported through `zwlr_layer_shell_v1` (wlroots, KDE Plasma, Sway, Hyprland, river).
Compositors without layer-shell fall back to X11/XWayland.

### Start with OS

Toggle **Start with OS** in the tray menu. On Linux this writes an XDG autostart entry; on Windows
it writes the current-user `Run` registry value.

---

## Using X-Hair

* **Tray → Toggle Overlay** (Alt + Shift + X)
* **Tray → Active Profile**: Fortnite, Valorant, CS2, Apex presets are pre-configured
* **Tray → Quick Presets**: favorites and recently used reticles
* **Tray → Open X-Hair Studio**: the on-demand designer/library/profiles/community window
* **Tray → Sync Community Hub**: refresh the GitHub-hosted catalog

The Studio window is created only when requested and dropped (all window, GPU, and font memory
released) when closed. The background overlay is event-driven: it repaints only when the active
crosshair, visibility, ADS, bloom, or weapon slot actually changes.

### Default profiles

| Game | Slot 1 | Slot 2 | Slot 3 | Slot 4 | Slot 5 | ADS (RMB hold) | Fire |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Fortnite Tactical | ADS micro-dot | Bugha AR | Tactical shotgun ring | Tactical SMG ring | Sniper mil-dot | ADS micro-dot | Bloom |
| Valorant | TenZ | ScreaM | hidden | — | — | unchanged | none |
| CS2 | s1mple | NiKo | hidden | — | — | unchanged | none |
| Apex Legends | ImperialHal | ImperialHal | — | Shotgun (Mouse4) | — | hide crosshair | none |

Edit any of these in **Studio → Tactical Profiles**.

---

## Repository layout

```
crates/
  xhair-core/       schema, share codes, 100 built-in presets, profiles, config, validator
  xhair-render/     pure-Rust tiny-skia vector rasterizer, PNG and SVG exporters
  xhair-platform/   Win32 / X11 / Wayland overlays, raw input, active-window detection
  xhair-community/  GitHub-hosted catalog sync and submission helpers
  xhair-app/        tray daemon, weapon-slot FSM, on-demand egui Studio
  xhair-cli/        headless validate / render-png / build-index / encode / decode
community/          JSON Schema, contributed crosshairs, contribution guide
assets/             the simple X logo (SVG and PNG)
.github/            issue form, PR template, release and community-hub workflows
```

---

## Building from source

Requirements: Rust 1.90+ and a C toolchain.

### Linux

```bash
# Build dependencies for the Studio + tray (Debian/Ubuntu names)
sudo apt install build-essential pkg-config libgtk-3-dev libayatana-appindicator3-dev \
                 libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev

cargo build --release -p xhair-app --target x86_64-unknown-linux-gnu
# binary: target/x86_64-unknown-linux-gnu/release/x-hair
```

### Windows

```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release -p xhair-app --target x86_64-pc-windows-msvc
# binary: target\x86_64-pc-windows-msvc\release\x-hair.exe
```

### Verify everything

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

### CLI

```bash
cargo run -p xhair-cli -- validate community/crosshairs
cargo run -p xhair-cli -- render-png community/crosshairs/valorant/valorant-community-cyan-dot.json out.png
cargo run -p xhair-cli -- build-index community/crosshairs dist
cargo run -p xhair-cli -- encode community/crosshairs/valorant/valorant-community-cyan-dot.json
cargo run -p xhair-cli -- decode 'XHAIR1:...' out.json
```

---

## Sharing and the Community Hub

A crosshair is a portable JSON document. X-Hair also packs the same JSON into a compact share code:

```
XHAIR1:<base64url(deflate(json))>
```

Paste a share code into **Studio → Designer → Import / export**, or submit it to the community with
**Studio → Community → Submission page**.

### Contributing (no code required)

1. Open the repository's **Issues → New issue → Submit a crosshair** form.
2. Paste your `XHAIR1:…` share code and pick the game.
3. CI validates the spec, renders a 128×128 PNG preview, and comments on the issue. A maintainer
   merges it into `community/crosshairs/<game>/<id>.json`.

### Contributing (pull request)

```bash
cp my-crosshair.json community/crosshairs/valorant/my-crosshair.json
cargo run -p xhair-cli -- validate community/crosshairs/valorant/my-crosshair.json
git checkout -b crosshair/my-crosshair
git add community/crosshairs/valorant/my-crosshair.json
git commit -m "community: add my-crosshair (Valorant)"
```

After merge, `.github/workflows/community-hub.yml` validates every file, renders previews into
`dist/previews/`, regenerates `dist/index.json`, and publishes it to GitHub Pages. The in-app
Community browser reads that index with ETag caching, so it works offline after the first sync.

See [community/CONTRIBUTING.md](community/CONTRIBUTING.md) for the full guide and the JSON Schema
at [community/schema/crosshair.schema.json](community/schema/crosshair.schema.json).

---

## Configuration

Config and cache live in the platform config directory:

* Windows: `%APPDATA%\xhair\X-Hair\config.toml`
* Linux: `~/.config/xhair/X-Hair/config.toml`

You can edit it by hand; unknown fields are rejected so typos fail loudly.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
