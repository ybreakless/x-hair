# Contributing a crosshair

Community crosshairs are plain JSON documents committed under `community/crosshairs/`.
You can contribute through an issue or a pull request; both paths are validated by CI.

## Rules

- Create the work yourself, or have permission from the creator.
- License the submitted crosshair under **CC0-1.0** so the catalog can redistribute it.
- One crosshair per file.
- The `id` must be lowercase kebab-case, unique across the catalog, and match the file name.
- Set `category` to `community` unless the crosshair is a tactical preset for a specific slot.
- Do not include game files, screenshots, DLLs, or any executable content.

## Submit through an issue (no Git required)

1. Export the crosshair from **X-Hair Studio → Designer → Import / export** as an `XHAIR1:` code.
2. Open **Issues → New issue → Submit a crosshair**.
3. Paste the code, pick the game, and confirm the license checkbox.
4. CI validates the spec and renders a preview; a maintainer merges the generated JSON.

## Submit a pull request

```bash
# 1. Copy an existing file as a template
cp community/crosshairs/valorant/valorant-community-cyan-dot.json \
   community/crosshairs/valorant/my-crosshair.json

# 2. Edit the id, name, author, tags, and layers. The id must match the file name.

# 3. Validate and generate the catalog locally
cargo run -p xhair-cli -- validate community/crosshairs/valorant/my-crosshair.json
cargo run -p xhair-cli -- render-png community/crosshairs/valorant/my-crosshair.json preview.png
cargo run -p xhair-cli -- build-index community/crosshairs dist

# 4. Open a pull request
```

After merge, `.github/workflows/community-hub.yml` rebuilds previews and the index and publishes
them to GitHub Pages. The Studio downloads that index with ETag caching.

## Schema

The authoritative schema is `community/schema/crosshair.schema.json`. The running validator is
`xhair_core::validate_spec`; it is stricter than raw JSON Schema where safety matters (layer count,
canvas bounds, colour and opacity ranges, and id syntax).

## Review checklist

- [ ] `cargo run -p xhair-cli -- validate community/crosshairs` passes.
- [ ] The id is unique and matches the file name.
- [ ] The preview is legible at 128×128 with the default background.
- [ ] The author field credits the creator.
- [ ] The CC0-1.0 checkbox is present in the issue or PR description.
