//! Shared tiled presentation for the Photon editor interfaces.
mod worker;

use std::collections::HashSet;
use std::time::Instant;

use comp_egui_viewport::{
    MutableTiledPaintCtx, TiledViewportPool, VIEWPORT_TILE_SIZE_PX, ViewportTransform,
    tile_texture_options_for_scale,
};
use editor_core::{SharedDocumentStore, build_level_dims, dirty_tiles_canvas_rect};
use editor_protocol::{DocumentId, DocumentSummary, EditorConfig};
use egui::{Rect, Vec2};
use worker::{CompletedCanvasWork, CompositorWorker, OverviewJob, OverviewJobKind, TileJob};

const MAX_TILE_UPLOADS_PER_FRAME_BURST: usize = 12;
const MAX_TILE_UPLOAD_BUDGET_MS: f64 = 3.0;

pub struct TiledCanvas {
    pub gpu_pool: TiledViewportPool,
    pub worker: CompositorWorker,
    pub last_doc_id: Option<DocumentId>,
    pub last_structural_gen: u64,
    last_doc_revision: u64,
    last_pixel_revision: u64,
    last_uploaded_revision: u64,
    in_flight_tiles: HashSet<(DocumentId, u64, u8, u32, u32)>,
    in_flight_overview: bool,
    deferred_overview_dirty_rect: Option<[u32; 4]>,
    pub gpu_uploads_total: u64,
    pub gpu_uploaded_bytes_total: u64,
    pub gpu_cache_hits_total: u64,
    pub gpu_cache_misses_total: u64,
    pub gpu_uploads_last_frame: u64,
    pub idle_gpu_uploads_total: u64,
    pub last_pan: [f32; 2],
    pub last_zoom: f32,
}

impl TiledCanvas {
    pub fn new(doc_store: SharedDocumentStore, config: &EditorConfig) -> Self {
        let cpu_budget = u64::from(config.performance.cpu_tile_cache_mib.max(16)) * 1024 * 1024;
        let gpu_budget = (config.performance.gpu_tile_budget_mib.max(16) as usize) * 1024 * 1024;
        Self {
            gpu_pool: TiledViewportPool::new(gpu_budget),
            worker: CompositorWorker::spawn(doc_store, cpu_budget),
            last_doc_id: None,
            last_structural_gen: 0,
            last_doc_revision: 0,
            last_pixel_revision: 0,
            last_uploaded_revision: 0,
            in_flight_tiles: HashSet::new(),
            in_flight_overview: false,
            deferred_overview_dirty_rect: None,
            gpu_uploads_total: 0,
            gpu_uploaded_bytes_total: 0,
            gpu_cache_hits_total: 0,
            gpu_cache_misses_total: 0,
            gpu_uploads_last_frame: 0,
            idle_gpu_uploads_total: 0,
            last_pan: [0.0, 0.0],
            last_zoom: 1.0,
        }
    }

    pub fn clear_document(&mut self) {
        self.gpu_pool.clear_document();
        self.worker.set_active_document(None, 0, 0);
        self.last_doc_id = None;
        self.last_structural_gen = 0;
        self.last_doc_revision = 0;
        self.last_pixel_revision = 0;
        self.last_uploaded_revision = 0;
        self.in_flight_tiles.clear();
        self.in_flight_overview = false;
        self.deferred_overview_dirty_rect = None;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_tiled_canvas(
    ctx: &egui::Context,
    stage_painter: &egui::Painter,
    canvas_area: Rect,
    doc_summary: &DocumentSummary,
    doc_store: &SharedDocumentStore,
    pipeline: &mut TiledCanvas,
    tf: ViewportTransform,
    pan: Vec2,
    zoom: f32,
    is_interacting: bool,
) {
    let doc_id = doc_summary.id;
    let level_dims = build_level_dims(doc_summary.width, doc_summary.height);

    // Fast read-lock probe first so idle / pan / zoom / metadata-only frames never take a write lock.
    let (structural_gen, doc_revision, drained_dirty) = {
        let probe = {
            let guard = match doc_store.read() {
                Ok(g) => g,
                Err(_) => return,
            };
            let Some(doc) = guard.get(doc_id) else {
                return;
            };
            (
                doc.structural_generation,
                doc.doc_revision,
                !doc.dirty_tiles.is_empty(),
            )
        };
        if probe.2 {
            let mut guard = match doc_store.write() {
                Ok(g) => g,
                Err(_) => return,
            };
            let Some(doc) = guard.get_mut(doc_id) else {
                return;
            };
            let dirty = doc.dirty_tiles.drain_all();
            (doc.structural_generation, doc.doc_revision, dirty)
        } else {
            (probe.0, probe.1, Vec::new())
        }
    };

    // Unique structural key combining doc_id + structural_generation so different docs never collide
    let pool_gen = (doc_id.0 << 32) ^ structural_gen;
    let doc_or_struct_changed =
        pipeline.last_doc_id != Some(doc_id) || pipeline.last_structural_gen != pool_gen;
    let was_stable_idle = !doc_or_struct_changed
        && drained_dirty.is_empty()
        && pipeline.last_doc_revision == doc_revision
        && !pipeline.in_flight_overview
        && pipeline.in_flight_tiles.is_empty()
        && (pipeline.last_pan[0] - pan.x).abs() < 1e-3
        && (pipeline.last_pan[1] - pan.y).abs() < 1e-3
        && (pipeline.last_zoom - zoom).abs() < 1e-5;

    if doc_or_struct_changed {
        pipeline.gpu_pool.ensure_generation(pool_gen);
        pipeline.in_flight_tiles.clear();
        pipeline.in_flight_overview = false;
        pipeline.deferred_overview_dirty_rect = None;
        pipeline.last_doc_id = Some(doc_id);
        pipeline.last_structural_gen = pool_gen;
        pipeline.last_doc_revision = doc_revision;
        pipeline.last_pixel_revision = doc_revision;
        pipeline.last_uploaded_revision = 0;
        pipeline
            .worker
            .set_active_document(Some(doc_id), structural_gen, doc_revision);
        pipeline.worker.enqueue_overview(OverviewJob {
            doc_id,
            structural_gen,
            doc_revision,
            kind: OverviewJobKind::Full,
        });
        pipeline.in_flight_overview = true;
    } else if !drained_dirty.is_empty() {
        pipeline.last_doc_revision = doc_revision;
        pipeline.last_pixel_revision = doc_revision;
        pipeline.last_uploaded_revision = 0;
        if let Some(dirty_rect) =
            dirty_tiles_canvas_rect(&drained_dirty, doc_summary.width, doc_summary.height)
        {
            pipeline
                .gpu_pool
                .mark_canvas_rect_stale(pool_gen, dirty_rect, &level_dims);
            pipeline
                .in_flight_tiles
                .retain(|(d, g, _, _, _)| !(*d == doc_id && *g == structural_gen));
            pipeline.worker.invalidate_dirty_tiles(
                doc_id,
                structural_gen,
                doc_revision,
                drained_dirty,
            );
            let ppp_now = ctx.pixels_per_point().clamp(0.5, 4.0);
            let active_lod_now =
                TiledViewportPool::choose_lod(tf.effective_scale * ppp_now, level_dims.len());
            let overview_lod = level_dims.len().saturating_sub(1) as u8;
            let has_ov = pipeline.gpu_pool.has_overview_generation(pool_gen);
            if is_interacting && has_ov && active_lod_now < overview_lod {
                // Phase P2 interactive mode: defer off-LOD overview refresh until gesture commit
                pipeline.deferred_overview_dirty_rect = match pipeline.deferred_overview_dirty_rect
                {
                    Some(prev) => Some([
                        prev[0].min(dirty_rect[0]),
                        prev[1].min(dirty_rect[1]),
                        prev[2].max(dirty_rect[2]),
                        prev[3].max(dirty_rect[3]),
                    ]),
                    None => Some(dirty_rect),
                };
            } else {
                let merged_rect = match pipeline.deferred_overview_dirty_rect.take() {
                    Some(prev) => [
                        prev[0].min(dirty_rect[0]),
                        prev[1].min(dirty_rect[1]),
                        prev[2].max(dirty_rect[2]),
                        prev[3].max(dirty_rect[3]),
                    ],
                    None => dirty_rect,
                };
                let ov_kind = if has_ov {
                    OverviewJobKind::Subrect(merged_rect)
                } else {
                    OverviewJobKind::Full
                };
                pipeline.worker.enqueue_overview(OverviewJob {
                    doc_id,
                    structural_gen,
                    doc_revision,
                    kind: ov_kind,
                });
                pipeline.in_flight_overview = true;
            }
        }
    } else if pipeline.last_doc_revision != doc_revision {
        // Metadata-only edit (e.g. RenameLayer, SetLayerLocked): 0 dirty tiles -> 0 recomposite, 0 upload!
        pipeline.last_doc_revision = doc_revision;
    }

    // Idle/commit phase: flush any deferred overview subrect accumulated during interactive drag
    if !is_interacting && let Some(deferred_rect) = pipeline.deferred_overview_dirty_rect.take() {
        let ov_kind = if pipeline.gpu_pool.has_overview_generation(pool_gen) {
            OverviewJobKind::Subrect(deferred_rect)
        } else {
            OverviewJobKind::Full
        };
        pipeline.worker.enqueue_overview(OverviewJob {
            doc_id,
            structural_gen,
            doc_revision,
            kind: ov_kind,
        });
        pipeline.in_flight_overview = true;
    }

    // Drain completed GPU uploads with time-budgeted cap (<= 3 ms or <= 12 tiles/frame)
    let ppp = ctx.pixels_per_point().clamp(0.5, 4.0);
    let effective_pixel_scale = tf.effective_scale * ppp;
    let tile_opts = tile_texture_options_for_scale(effective_pixel_scale);
    let tile_bytes = (VIEWPORT_TILE_SIZE_PX as u64) * (VIEWPORT_TILE_SIZE_PX as u64) * 4;

    let upload_t0 = Instant::now();
    let mut tile_uploads_this_frame = 0usize;
    let mut total_uploads_this_frame = 0u64;
    let mut hit_upload_cap = false;
    while let Some(done) = pipeline.worker.try_recv() {
        match done {
            CompletedCanvasWork::OverviewFull {
                doc_id: d,
                structural_gen: g,
                doc_revision: rev,
                size,
                rgba8,
            } => {
                if d == doc_id && g == structural_gen && rev >= pipeline.last_uploaded_revision {
                    pipeline.in_flight_overview = false;
                    let bytes = (size[0] as u64) * (size[1] as u64) * 4;
                    pipeline
                        .gpu_pool
                        .upload_overview(ctx, pool_gen, size, &rgba8);
                    pipeline.gpu_uploads_total += 1;
                    pipeline.gpu_uploaded_bytes_total += bytes;
                    total_uploads_this_frame += 1;
                    if rev < pipeline.last_pixel_revision {
                        pipeline.worker.enqueue_overview(OverviewJob {
                            doc_id,
                            structural_gen,
                            doc_revision,
                            kind: OverviewJobKind::Full,
                        });
                        pipeline.in_flight_overview = true;
                    }
                }
            }
            CompletedCanvasWork::OverviewPartial {
                doc_id: d,
                structural_gen: g,
                doc_revision: rev,
                subrect,
            } => {
                if d == doc_id && g == structural_gen && rev >= pipeline.last_uploaded_revision {
                    pipeline.in_flight_overview = false;
                    let bytes = (subrect.size[0] as u64) * (subrect.size[1] as u64) * 4;
                    if pipeline.gpu_pool.update_overview_partial(
                        pool_gen,
                        subrect.pos,
                        subrect.size,
                        &subrect.rgba8,
                    ) {
                        pipeline.gpu_uploads_total += 1;
                        pipeline.gpu_uploaded_bytes_total += bytes;
                        total_uploads_this_frame += 1;
                    } else {
                        // Overview not resident yet -> request full overview
                        pipeline.worker.enqueue_overview(OverviewJob {
                            doc_id,
                            structural_gen,
                            doc_revision,
                            kind: OverviewJobKind::Full,
                        });
                        pipeline.in_flight_overview = true;
                    }
                }
            }
            CompletedCanvasWork::TileBatch {
                doc_id: d,
                structural_gen: g,
                doc_revision: rev,
                tiles,
            } => {
                for (key, _) in &tiles {
                    pipeline.in_flight_tiles.remove(&(
                        d,
                        key.generation,
                        key.level,
                        key.tile_x,
                        key.tile_y,
                    ));
                }
                // Atomic visible-batch swap: upload EVERY tile in this revision together in the
                // same frame so no partial/torn regions can ever appear on screen.
                if d == doc_id && g == structural_gen && rev >= pipeline.last_uploaded_revision {
                    let keep_stale = rev < pipeline.last_pixel_revision;
                    pipeline.last_uploaded_revision = rev;
                    for (mut key, upload) in tiles {
                        key.generation = pool_gen;
                        pipeline.gpu_pool.upload_tile_with_options_and_stale(
                            ctx, key, upload, tile_opts, keep_stale,
                        );
                        pipeline.gpu_uploads_total += 1;
                        pipeline.gpu_uploaded_bytes_total += tile_bytes;
                        total_uploads_this_frame += 1;
                        tile_uploads_this_frame += 1;
                    }
                }
            }
            CompletedCanvasWork::Tile {
                doc_id: d,
                doc_revision: rev,
                mut key,
                upload,
            } => {
                pipeline.in_flight_tiles.remove(&(
                    d,
                    key.generation,
                    key.level,
                    key.tile_x,
                    key.tile_y,
                ));
                if d == doc_id
                    && key.generation == structural_gen
                    && rev >= pipeline.last_pixel_revision
                {
                    key.generation = pool_gen;
                    pipeline
                        .gpu_pool
                        .upload_tile_with_options(ctx, key, upload, tile_opts);
                    pipeline.gpu_uploads_total += 1;
                    pipeline.gpu_uploaded_bytes_total += tile_bytes;
                    total_uploads_this_frame += 1;
                    tile_uploads_this_frame += 1;
                    if tile_uploads_this_frame >= MAX_TILE_UPLOADS_PER_FRAME_BURST
                        || upload_t0.elapsed().as_secs_f64() * 1000.0 >= MAX_TILE_UPLOAD_BUDGET_MS
                    {
                        hit_upload_cap = true;
                        break;
                    }
                }
            }
        }
    }

    // Paint composited canvas with zero alpha double-compositing
    let report = pipeline
        .gpu_pool
        .paint_mutable_tiled_canvas(MutableTiledPaintCtx {
            painter: stage_painter,
            canvas_rect: canvas_area,
            image_rect: tf.image_rect,
            structural_generation: pool_gen,
            level_dims: &level_dims,
            effective_pixel_scale,
        });

    pipeline.gpu_cache_hits_total += report.gpu_cache_hits;
    pipeline.gpu_cache_misses_total += report.gpu_cache_misses;

    // Schedule missing + stale + filter-mismatch visible tiles first, then 1-tile prefetch ring
    let mut to_enqueue = Vec::new();
    for &(tx, ty) in report
        .missing_visible_tiles
        .iter()
        .chain(report.stale_visible_tiles.iter())
        .chain(report.filter_mismatch_tiles.iter())
    {
        let flight_key = (doc_id, structural_gen, report.active_lod, tx, ty);
        if pipeline.in_flight_tiles.insert(flight_key) {
            to_enqueue.push(TileJob {
                doc_id,
                structural_gen,
                doc_revision,
                lod: report.active_lod,
                tile_x: tx,
                tile_y: ty,
                is_visible: true,
            });
        }
    }
    if !is_interacting
        && report.missing_visible_tiles.is_empty()
        && report.stale_visible_tiles.is_empty()
        && !hit_upload_cap
    {
        for &(tx, ty) in &report.missing_prefetch_tiles {
            let flight_key = (doc_id, structural_gen, report.active_lod, tx, ty);
            if pipeline.in_flight_tiles.insert(flight_key) {
                to_enqueue.push(TileJob {
                    doc_id,
                    structural_gen,
                    doc_revision,
                    lod: report.active_lod,
                    tile_x: tx,
                    tile_y: ty,
                    is_visible: false,
                });
            }
        }
    }
    if !to_enqueue.is_empty() {
        pipeline.worker.enqueue_tiles(&to_enqueue);
    }

    pipeline.gpu_uploads_last_frame = total_uploads_this_frame;
    if was_stable_idle && total_uploads_this_frame > 0 {
        pipeline.idle_gpu_uploads_total += total_uploads_this_frame;
    }
    pipeline.last_pan = [pan.x, pan.y];
    pipeline.last_zoom = zoom;

    // Only request repaint if we hit the per-frame upload cap and still have completed tiles waiting.
    // Otherwise the worker thread calls `ctx.request_repaint()` when new tiles finish -> 0 idle repaints!
    if hit_upload_cap {
        ctx.request_repaint();
    }
}
