# AI Agent Instructions — Photon Editor (`photon-editor` Standalone Monorepo)

> Monorepo độc lập của **Photon Editor** kết hợp **Photon Editor Engine** (`editor-protocol`, `editor-core`, `editor-host`, `editor-headless`, `editor-cli`, `editor-canvas`) + **L1/L2 in-repo** (`crates/framework/*`, `crates/components/*`) + **Patchy-style GUI** (`crates/apps/photon-editor-v2/gui`).

## 0. Tài liệu cần đọc khi bắt đầu

1. Tệp này (`AGENTS.md`) + [`crates/apps/photon-editor-v2/AGENTS.md`](crates/apps/photon-editor-v2/AGENTS.md)
2. Lộ trình v2: [`docs/plans/photon-editor-v2-roadmap.md`](docs/plans/photon-editor-v2-roadmap.md)
3. Quy tắc engine / backend: [`crates/apps/image-editor/AGENTS.md`](crates/apps/image-editor/AGENTS.md)
4. Quy tắc L1/L2: [`crates/framework/AGENTS.md`](crates/framework/AGENTS.md), [`crates/components/AGENTS.md`](crates/components/AGENTS.md)

## 1. Kiến trúc & Ranh giới 3 Tầng (`L3 -> L2 -> L1`)

- **L1 (`crates/framework/fw-*`)**: Hạ tầng không GUI (`fw-protocol`, `fw-storage`, `fw-runtime`, `fw-observe`, `fw-ipc`, `fw-cli`, `fw-mcp`, `fw-shell`, `fw-automation`). Không phụ thuộc L2/L3.
- **L2 (`crates/components/comp-*`)**: Thành phần dùng chung (`comp-image`, `comp-dir-scan`, `comp-open`, `comp-egui-viewport`, `comp-egui-kit` kèm `comp_egui_kit::sharp`). Không phụ thuộc L3.
- **L3 (`crates/apps/image-editor/*` + `crates/apps/photon-editor-v2/gui`)**:
  - `editor-protocol`, `editor-core`, `editor-host`, `editor-headless`: `0%` phụ thuộc GUI.
  - `editor-cli` (`photon-image-editorctl`): `0%` GUI, `0%` decoder, `0%` `fw-runtime`/`editor-core`/`editor-host`.
  - `editor-canvas`: GPU tiled viewport + worker compositing dùng chung.
  - `editor-v2-gui` (`photon-editor-v2`): Giao diện và cơ chế vận hành chuẩn Patchy (`/home/huynhat/Projects/Patchy`).

## 2. Kiểm chứng Chuẩn

```bash
just check                                   # check_deps.py + fmt + clippy -D warnings + test
just build photon-editor-v2 --with-headless  # build GUI + CLI + headless + photon-mcp
just install-dev photon-editor-v2            # cài bản dev song song vào ~/.local/bin
```
