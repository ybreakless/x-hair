# Security policy

## Reporting a vulnerability

Open a private security advisory at
<https://github.com/ybreakless/x-hair/security/advisories/new>. Please do not file a public issue
for memory-safety, privilege, or remote-input problems. You can expect an initial response within
seven days.

## Threat model

X-Hair is a local desktop overlay. It does not read or write game memory, inject code, hook
graphics APIs, or execute downloaded content. The relevant attack surfaces are:

1. Untrusted community JSON and share codes.
2. Files written under the user's config, cache, and autostart directories.
3. Native OS APIs used by the overlay, input listeners, tray, and autostart code.
4. The single outbound HTTPS request used to fetch the community index.

## Controls

- **Community data is data, not code.** Share codes are deflate-compressed JSON, decoded with a
  size limit and validated by `xhair_core::validate_spec` before use. Catalog entries carry a
  SHA-256 over canonical JSON and the app verifies it before import.
- **Index download limits.** The catalog request has 8 s connect / 15 s read timeouts and an
  8 MiB body cap; catalogs over 10,000 entries or with duplicate ids are rejected.
- **Paths.** Catalog preview paths and crosshair ids are restricted to safe relative slugs.
  User crosshairs are stored as `<safe-id>.json` under the app config directory. No catalog field
  can select an arbitrary filesystem path.
- **No SQL, shell, or eval.** The only process launches are reopening the current executable for
  the Studio and the platform URL opener (`xdg-open` / `explorer`) with a URL built from the fixed
  GitHub repository and percent-encoded parameters. The URL opener refuses schemes other than
  `https://github.com/`.
- **Writes are user-scoped.** Config, cache, autostart, and crosshair writes stay in the current
  user's directories. Config and community-cache writes use a temporary file followed by a
  rename; Wayland shared-memory files are created with `create_new` and unlinked immediately.
- **No secrets.** The project reads no tokens, passwords, or environment credentials. The release
  workflows only use the ephemeral `GITHUB_TOKEN`.

## Native code

`unsafe` is limited to platform bindings: `windows` Win32 calls, `x11rb` / XFixes, Wayland
protocol objects, GTK/muda/tray-icon calls, and the Linux evdev and Windows Raw Input readers.
Each block is kept small and scoped; input buffers are length-checked against the OS-reported
size, and window handles are closed on every path.

## Dependency audit

Run:

```bash
cargo audit
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

As of the `v0.1.0` release, `cargo audit` reports **zero vulnerabilities** and two informational
warnings:

| Advisory | Crate | Assessment |
| --- | --- | --- |
| RUSTSEC-2024-0429 | `glib 0.18.5` | Unsound iterator impls for `glib::VariantStrIter`. X-Hair does not use that type; the crate arrives through GTK 3 tray support. Upstream fix is glib 0.20, blocked by the GTK 3 binding used by `muda`. |
| RUSTSEC-2024-0370 | `proc-macro-error 1.0.4` | Unmaintained build-time proc macro; not present in the shipped binary. |

Both are tracked here rather than silenced. Re-run `cargo audit` after dependency updates.
