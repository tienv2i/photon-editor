# Photon Editor v2 — Kiến trúc Cốt lõi & Lộ trình Clone Cơ chế + Layout Patchy

> **Mục tiêu**: Hoàn thiện `photon-editor-v2` (`crates/apps/photon-editor-v2/gui/`) bằng cách **tái sử dụng toàn bộ engine đã trưởng thành của Photon** (`editor-protocol`, `editor-core`, `editor-host`, `editor-canvas`, `comp-egui-kit`, `comp-egui-viewport`) đồng thời **clone sâu giao diện, component, dialog/panel và cơ chế vận hành của Patchy**.
> **Quy tắc bắt buộc riêng cho v2**: [`crates/apps/photon-editor-v2/AGENTS.md`](../../crates/apps/photon-editor-v2/AGENTS.md).

---

## 1. Kiến trúc tổng thể & Quy tắc tổ chức mã (Growth Rule)

Để tránh lặp lại tình trạng file GUI phình to khó bảo trì ở v1 (`right_panels.rs` ~309 KB, `canvas_stage.rs` ~229 KB), `photon-editor-v2` áp dụng **Growth Rule** kiểu Patchy — tách rõ từng vùng trách nhiệm thành module nhỏ, dễ đọc, dễ test:

```text
crates/apps/photon-editor-v2/gui/src/
├── main.rs            # Bootstrap runtime, eframe, StartedEditorHost (mỏng)
├── app.rs             # EditorApp orchestrator: frame loop, pending dialogs, status feedback
├── session.rs         # DocumentSession (per-tab view state), WorkspaceUiState (ui_state.json), GestureLock
├── commands.rs        # CommandId, CommandDef, CommandRegistry (1 nguồn chân lý cho Menu + Hotkey + Enabled)
├── menus.rs           # Top MenuBar chuẩn Patchy (File, Edit, Image, Layer, Select, Filter, View, Window, Help)
├── options_bar.rs     # Options Bar 1 hàng cố định chiều cao (34pt), nhóm theo công cụ
├── tool_rail.rs       # Left Tool Palette theo cụm Patchy + Footer (FG/BG swatches, Swap/Default, Quick Mask)
├── doc_tabs.rs        # Document Tabs (dirty *, nút đóng ×, middle-click close, context menu)
├── start_panel.rs     # Home / Start Screen kiểu Patchy (Header + New/Open + Recent Files + Filter)
├── status_bar.rs      # Status Bar kiểu Patchy (Zoom % + Preset + Fit | Document Info | Selection | Message)
├── canvas.rs          # TiledCanvas viewport: HiDPI zoom ladder, open-at-100%, resize re-anchor, scrollbars
├── panels/
│   ├── mod.rs         # Right Dock Column (Patchy layout: Color trên, Layers giữa fill, Properties/History/Info dưới)
│   ├── color.rs       # Color Panel (FG/BG, RGB/HSV sliders, Hex, Swap/Default)
│   ├── layers.rs      # Layers Panel (Blend/Opacity/Fill, Eye/Lock, Group/Mask, Footer actions)
│   ├── history.rs     # History Panel (Original + click JumpHistory)
│   └── properties.rs  # Properties & Info Panel (context-sensitive theo layer/doc)
└── new_document.rs    # New Document Dialog (templates, Recent, Saved, units/PPI)
```

---

## 2. 6 Cơ chế cốt lõi học từ Patchy

1. **Tách 3 tầng State (`Document` vs `DocumentSession` vs `App Tool State`)**:
   - `Document` nằm ở `editor-core` (pixel tiles, layers, undo history, dirty flag).
   - `DocumentSession` nằm ở GUI v2, gắn theo từng `DocumentId`: giữ `pan`, `zoom`, `fit`, `last_viewport_size`, `extras_visible`, `pixel_grid_visible`. Chuyển tab không bao giờ làm mất góc nhìn.
   - `WorkspaceUiState` lưu xuống `ui_state.json` riêng của v2 (độ rộng right dock, trạng thái collapse/visible của từng panel, theme, tool options).
2. **Command & Hotkey Registry tập trung (`commands.rs`)**:
   - Mọi lệnh đi qua `CommandId` với nhãn, phím tắt mặc định, điều kiện `requires_document` / `requires_layer`.
   - Tự động nhường phím tắt khi `ctx.wants_keyboard_input()` (đang gõ trong `TextEdit` / `DragValue`), đang mở modal dialog, hoặc đang giữ gesture kéo chuột.
   - Có unit test kiểm tra không trùng phím tắt mặc định (`no_duplicate_default_shortcuts`).
3. **Single Active Gesture & Tách Preview vs Commit**:
   - Đang kéo chuột trên canvas (`ActiveGesture`) → khóa đổi tool, khóa chuyển tab, khóa Undo/Redo, và chặn trackpad scroll/pinch (tránh chạm lòng bàn tay trượt canvas).
   - Mất focus hoặc nhấn `Esc` → hủy gesture sạch sẽ, không kẹt trạng thái.
   - Mọi thao tác kéo đi qua 2 pha: Interactive Preview (`is_interacting = true`) → Commit 1 bước Undo khi thả chuột / bấm Apply.
4. **HiDPI, Zoom Ladder & Quy tắc hiển thị sắc nét (`canvas.rs`)**:
   - Mở ảnh nhỏ hơn viewport ở **100%** (1 pixel ảnh = 1 pixel màn hình vật lý); chỉ `Fit` khi ảnh lớn hơn khung nhìn (`fit_to_view_without_enlarging`).
   - Zoom Ladder chuẩn Photoshop/Patchy cho `Ctrl+` / `Ctrl-` và menu Zoom presets (`12.5%` → `800%`, max `6400%`).
   - Khi resize cửa sổ hoặc ẩn/hiện panel: giữ nguyên điểm ảnh ở tâm viewport (`reanchor_on_resize`) thay vì làm nhảy canvas.
   - Pixel Grid ở mức zoom sâu (`>= 600%`) và `View > Extras (Ctrl+H)`.
5. **Bố cục chuẩn Patchy & Phản hồi trạng thái rõ ràng**:
   - **Options Bar**: 1 hàng cố định chiều cao `34pt`, nhóm theo thứ tự `Tool/Mode | Size | Blend/Opacity | Tool Settings | Checkboxes | Actions`.
   - **Right Panel Column**: Mặc định trên → dưới là `Color` (mở, chiều cao gọn), `Layers` (mở, chiếm toàn bộ không gian dư), và nhóm `Properties | History | Info` (thu gọn ở đáy). Hỗ trợ gập/mở từng section, kéo đổi độ rộng cột, và lưu layout.
   - **Status Feedback**: Mọi từ chối hợp lệ (VD: chưa chọn layer, layer bị khóa) hoặc kết quả thao tác đều hiển thị rõ trên Status Bar (có phân biệt thông báo thường / lỗi), không im lặng bỏ qua.
6. **An toàn File & Vòng đời Tài liệu**:
   - Đóng tab có thay đổi chưa lưu (`dirty == true`) hiển thị hộp thoại xác nhận (`Save / Don't Save / Cancel`).
   - Hỗ trợ kéo-thả file từ OS vào cửa sổ (`comp_egui_kit::poll_file_drop`).
   - Ghi file luôn qua đường atomic của `editor-core` / `fw-storage`.

---

## 3. Lộ trình phát triển 5 mốc

| Mốc | Nội dung chính | Trạng thái |
|---|---|---|
| **Mốc 0** | Dựng bộ cốt lõi: tách module sạch (`app`, `session`, `commands`, `menus`, `tool_rail`, `options_bar`, `doc_tabs`, `start_panel`, `status_bar`, `panels/*`), `DocumentSession` per-tab, `CommandRegistry`, `WorkspaceUiState` (`ui_state.json`), clone layout Patchy, nâng cấp `canvas.rs` (open at 100%, zoom ladder, resize re-anchor) | ✅ Hoàn tất |
| **Mốc 1** | Hoàn thiện File I/O (`Save`, `Save As`, `Export`), xác nhận đóng tab `dirty`, kéo-thả file, Start Panel với Recent Files thật, Pixel Grid (`>= 600%`), Clipboard (`Cut/Copy/Copy Merged/Paste/Paste Into Selection`) và Rulers (`Ctrl+R`) + Guides kéo thả | ✅ Hoàn tất |
| **Mốc 2** | Nâng cấp Right Dock, Layers Panel đầy đủ (live pixel & mask thumbnails, drag-reorder, mask link/target, clipping mask, group tree expand/collapse, double-click chỉnh Adjustment Layer, nút `Adj` ở footer, context menu), Color Panel (FG/BG, HSV/RGB, SV square, Hex) | ✅ Hoàn tất |
| **Mốc 3** | Lớp `ToolController` / `ActiveGesture` thống nhất + mở khóa công cụ cốt lõi (`Select/Move`, `Marquee`, `Lasso`, `Magic Wand`, `Crop`, `Brush`, `Eraser`, `Gradient`, `Eyedropper`, `Hand`, `Zoom`) + Options Bar động đầy đủ + lưu `ToolOptions` | ✅ Hoàn tất (bộ cốt lõi) |
| **Mốc 4** | Nối Adjustments (17 loại Photon + Patchy, `Image > Adjustments` + `Layer > New Adjustment Layer`, Histogram, Curves tương tác, Presets) & Filters (10 loại + `Last Filter Ctrl+F`) với Live Preview modal; mở khóa `Shape`, `Text`, `Pen`, `Path Select`, `Free Transform (Ctrl+T)` | ✅ Hoàn tất |
| **Mốc 5** | Nâng cao từ Patchy: Command Search (`Ctrl+K`), Tool Flyouts trên Tool Rail (`Marquee: Rect/Ellipse`, `Fill: Gradient/Paint Bucket`) *(còn Document Recovery auto-save, Layer Styles, Smart Objects)* | 🚧 Phần lõi xong |
