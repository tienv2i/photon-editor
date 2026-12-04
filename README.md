# Photon Editor

Standalone monorepo for **Photon Editor** — combining Photon's tiled raster/vector engine (`editor-protocol`, `editor-core`, `editor-host`, `editor-headless`, `editor-cli`, `editor-canvas`) with a Patchy-inspired UI and interaction model (`crates/apps/photon-editor-v2/gui`) and in-repo L1/L2 crates (`crates/framework/*`, `crates/components/*`).

## Workspace Layout

- `crates/framework/fw-*` — L1 runtime, storage, IPC, CLI, MCP (`photon-mcp`), automation.
- `crates/components/comp-*` — L2 image codecs, viewport math, sharp/standard `egui` UI kit (`comp-egui-kit`).
- `crates/apps/image-editor/{protocol,core,host,headless,cli,canvas}` — Editor engine, sparse 256×256 CoW tile store, compositor, headless service, CLI (`photon-image-editorctl`), and GPU tile canvas.
- `crates/apps/photon-editor-v2/gui` — Main desktop GUI (`photon-editor-v2`) implementing Patchy's seamless IDE dock, options bar, tool palette, SVG icon system, and workflows.

## Build & Verify

```bash
just check                                   # Dependency gates, rustfmt, clippy (-D warnings), tests
just build photon-editor-v2 --with-headless  # Debug build (GUI, CLI, headless, MCP)
just run photon-editor-v2                    # Run GUI
just install-dev photon-editor-v2            # Install isolated -dev channel into ~/.local
```

## License

Apache-2.0 (`LICENSE`).
