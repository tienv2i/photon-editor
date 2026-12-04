# AI Agent Rules — Photon Editor v2 (`crates/apps/photon-editor-v2/*`)

> **Định vị sản phẩm**: `photon-editor-v2` là phiên bản **clone sâu giao diện, component, dialog, panel và cơ chế vận hành từ Patchy** (`/home/huynhat/Projects/Patchy`) đặt trên nền **engine có sẵn của Photon Editor** (`editor-protocol`, `editor-core`, `editor-host`, `editor-canvas`, `comp-egui-kit`, `comp-egui-viewport`).

Tuân thủ đồng thời `AGENTS.md` gốc và các quy tắc chuyên biệt dưới đây cho `photon-editor-v2`.

---

## 1. Nguyên tắc Patchy-First (Clone & Port sâu từ Patchy)

1. **Đọc đặc tả Patchy trước khi dựng UI/Component mới**:
   - Trước khi thiết kế hoặc port bất kỳ dialog, panel, toolbar, hoặc tương tác nào cho `photon-editor-v2`, **bắt buộc** đối chiếu tài liệu và bố cục tương ứng của Patchy tại `/home/huynhat/Projects/Patchy/docs/` (ví dụ: `ui-conventions*.md`, `options-bar.md`, `right-docks*.md`, `layer-panel*.md`, `tool-palette*.md`, `view-navigation*.md`, `new-document.md`, `adjustments-calibration.md`, `crop-tool.md`, `free-transform.md`).
   - Không dựng giao diện sơ sài kiểu placeholder khi Patchy đã có thiết kế chuẩn; cố gắng port trọn vẹn cả **bố cục**, **trạng thái tương tác**, **xử lý edge-case**, và **độ hoàn thiện thị giác** sang `egui` / `comp-egui-kit`.
2. **Tái sử dụng 100% Backend Photon có sẵn**:
   - Mọi xử lý pixel, tile CoW 256×256, compositing, Undo/Redo, Selection, Brush, Filters/Adjustments, Vector/Text, Transform, `.ora`/`.psd` I/O đi qua `editor-protocol`, `editor-core`, `editor-host`, và `editor-canvas`.
   - Tuyệt đối không nhân bản logic xử lý ảnh/compositor sang `editor-v2-gui`.
   - Khi phát hiện lỗi hoặc thiếu sót ở component dùng chung L2 (`comp-egui-kit`), ưu tiên cải thiện thẳng tại `comp-egui-kit` (kèm unit test, không làm hỏng v1/Viewer/Manager) để cả suite cùng được hưởng lợi.

---

## 2. Luật Giao diện & Component Bắt buộc của `photon-editor-v2`

1. **Seamless IDE Dock Tuyệt đối (0 viền đôi, 0 viền ngoài, 0 gutter)**:
   - Mọi panel bao quanh canvas (`menu_bar`, `options_bar`, `tool_rail`, `doc_tabs`, `status_bar`, `right_dock_column`, và các section trong dock phải) dùng `.show_separator_line(false)` và **không** đặt `.stroke(...)` 4 cạnh.
   - Chỉ vẽ duy nhất **1 đường hairline `1 pt`** (`palette.border`) đúng mép tiếp giáp bên trong giữa hai vùng chức năng.
   - Các section trong Right Dock (`Color`, `Layers`, `Properties | History | Info`) xếp sát nhau, nền `bg_surface` liên tục, không viền card/bo góc thừa.
2. **Màn hình Khởi động Trắng (Patchy Home Screen)**:
   - Khi `state.documents.is_empty()`, **ẩn hoàn toàn** Options Bar, Left Tool Rail, Right Dock, Document Tabs và Status Bar — chỉ chừa **Menu Bar** và **Start Panel** (mô tả ứng dụng + `New Document` / `Open…`, chỉ hiện `Recent Files` khi có lịch sử).
   - Khi có ít nhất 1 tài liệu mở, tự động hiển thị lại toàn bộ workspace theo `ui_state.json`.
3. **Bộ Icon SVG 32×32 của Patchy (`src/icons.rs`)**:
   - Dùng bộ SVG gốc của Patchy lưu tại `crates/apps/photon-editor-v2/gui/assets/icons/`, raster qua `resvg`/`usvg` với cơ chế tự ánh xạ màu theo theme (`#dce2eb` → `palette.text_primary`, `#74c0ff` → `palette.accent`), cache theo `(icon, px, ink, accent)` để `0` chi phí lúc idle và đổi màu tức thì giữa Dark/Light.
   - Nút icon phẳng (`patchy_icon_button`): trong suốt lúc nghỉ, chỉ hiện nền/viền khi hover hoặc selected.
4. **Bộ mở rộng L2 Góc vuông sắc nét (`comp_egui_kit::sharp`)**:
   - Toàn bộ dialog và nút phẳng góc vuông của `photon-editor-v2` dùng trực tiếp bộ mở rộng L2 opt-in `comp_egui_kit::sharp` (`apply_sharp_visuals`, `sharp_button`, `sharp_modal_dialog`, `sharp_confirm_dialog`) — **không** ảnh hưởng tới mặc định bo góc của Viewer, Manager hay Editor v1.
   - `sharp_modal_dialog` vẽ title bar gọn **`28 pt`** căng khớp 100% với viền ngoài (0 lệch viền), nút đóng `×` sát mép phải, kéo di chuyển được, có scrim nền, hỗ trợ `Esc`/`Enter`, và **`CornerRadius::ZERO`** trên toàn bộ cửa sổ, menu, nút nhấn, ô nhập và thẻ giao diện.
5. **Top Bar gọn (`24 pt` Menu + `30 pt` Options Bar)**:
   - Menu Bar cố định `24 pt` (`Margin::symmetric(6, 1)`), Options Bar 1 hàng cố định `30 pt` sắp xếp nhóm điều khiển theo đúng thứ tự Patchy: `Tool Icon & Name | Modes/Presets | Size | Blend/Opacity/Feather | Tool Settings | Checkboxes | Actions`.
6. **Right Panel Column chuẩn Patchy**:
   - Thứ tự mặc định từ trên xuống: **Color** (mở, 2D SV square + Hue bar + HSV/RGB + Hex + FG/BG), **Layers** (mở, fill section chiếm toàn bộ chiều cao dư, có Blend/Opacity, Lock + Name filter, live thumbnails trên nền checkerboard, inline rename, context menu, footer phẳng), và nhóm tab **Properties | History | Info** (gập mặc định ở đáy).

---

## 3. Cơ chế Vận hành Cốt lõi (Patchy Engineering Invariants)

1. **Tách 3 tầng State**:
   - `Document` (`editor-core`): dữ liệu ảnh, layer, undo history, `dirty`.
   - `DocumentSession` (`session.rs`, gắn theo `DocumentId`): `pan`, `zoom`, `extras_visible`, `pixel_grid_visible`, `last_viewport_size`. Đổi tab không bao giờ làm reset góc nhìn.
   - `WorkspaceUiState` (`ui_state.json`): độ rộng dock, collapse/visible từng panel, `show_panel_titles`, `theme`, `recent_files`, và `tool_options` (lưu bền bỉ qua các phiên).
2. **Command & Hotkey Registry tập trung (`commands.rs`)**:
   - Một nguồn chân lý duy nhất cho Menu Bar, Tool Rail, Context Menu và Shortcuts.
   - Tự động nhường phím tắt khi `egui_wants_keyboard_input()`, đang mở modal dialog, hoặc đang có `ActiveGesture`.
   - Bắt buộc duy trì unit test `no_duplicate_default_shortcuts`.
3. **Single Active Gesture & Phản hồi Trạng thái rõ ràng**:
   - Khi đang kéo chuột trên canvas (`ActiveGesture::CanvasPan` / `ToolDrag`), khóa chuyển tab, đổi tool, Undo/Redo và chặn trackpad scroll/pinch.
   - `Esc` hủy sạch mọi gesture hoặc phiên pending (`Crop`, `Transform`…).
   - Mọi thao tác bị từ chối (chưa chọn layer, layer đang khóa…) phải hiển thị thông báo rõ ràng trên Status Bar, không im lặng bỏ qua.
4. **Canvas HiDPI & Zoom**:
   - Mở ảnh nhỏ hơn viewport ở **100%**, chỉ `Fit` khi ảnh lớn hơn khung nhìn.
   - Dùng Zoom Ladder chuẩn (`Ctrl+`/`Ctrl-`/Zoom tool), giữ tâm khi resize, và hiện Pixel Grid khi zoom `>= 600%` (theo `Extras` + `Pixel Grid`).
5. **Growth Rule (Chống phình to file)**:
   - Giữ cấu trúc module tách biệt theo domain (`app.rs`, `session.rs`, `commands.rs`, `icons.rs`, `menus.rs`, `options_bar.rs`, `tool_rail.rs`, `doc_tabs.rs`, `start_panel.rs`, `status_bar.rs`, `canvas.rs`, `tools.rs`, `tool_options.rs`, `panels/*`, `dialogs/*`). Không dồn toàn bộ UI vào 1–2 file lớn.

---

## 4. Kiểm chứng

- Thay đổi cục bộ trong `photon-editor-v2`:
  ```bash
  cargo fmt -p editor-v2-gui
  cargo test -p editor-v2-gui
  cargo clippy -p editor-v2-gui --all-targets -- -D warnings
  ```
- Khi chạm thêm `comp-egui-kit`: chạy thêm `cargo test -p comp-egui-kit && cargo clippy -p comp-egui-kit --all-targets -- -D warnings`.
