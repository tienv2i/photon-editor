mod app;
mod canvas;
mod commands;
mod dialogs;
mod doc_tabs;
mod icons;
mod menus;
mod new_document;
mod options_bar;
mod panels;
mod session;
mod start_panel;
mod status_bar;
mod tool_options;
mod tool_rail;
mod tools;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;
use comp_egui_kit::{ThemeController, ThemeMode, install_builtin_noto, set_use_svg_icons};
use editor_host::{HostLaunchConfig, StartedEditorHost};
use fw_observe::DebugRouter;
use fw_protocol::{ClientKind, Envelope};
use fw_storage::AppBranding;

#[derive(Parser)]
#[command(version, about = "Photon Editor v2")]
struct Cli {
    #[arg(long)]
    profile: Option<String>,
    #[arg(long)]
    sandbox_dir: Option<PathBuf>,
    #[arg(long, default_value = "default")]
    instance: String,
    path: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let context = Arc::new(Mutex::new(None::<egui::Context>));
    let wake_context = Arc::clone(&context);
    let wake = Arc::new(move || {
        if let Ok(slot) = wake_context.lock()
            && let Some(ctx) = slot.as_ref()
        {
            ctx.request_repaint();
        }
    });
    let host = StartedEditorHost::start_with_branding(
        runtime.handle(),
        HostLaunchConfig {
            profile: cli.profile,
            sandbox_dir: cli.sandbox_dir,
            instance: cli.instance,
            mode: "gui".to_owned(),
            create_default_doc: false,
            initial_target: cli.path,
            repaint_hook: Some(wake.clone()),
            ..HostLaunchConfig::default()
        },
        DebugRouter::headless(),
        AppBranding::simple(
            "photon-editor-v2",
            "io.github.tienv2i.Photon.EditorV2",
            "Photon Editor v2",
            "PHOTON_EDITOR_V2",
        ),
    )?;

    let mut quit = host.quit_rx.clone();
    runtime.spawn(async move {
        let _ = quit.changed().await;
        wake();
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id(&host.identity.app_id)
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([800.0, 520.0]),
        ..Default::default()
    };
    let state = host.core.subscribe_state();
    let quit = host.quit_rx.clone();
    let core = host.core.clone();
    let handle = runtime.handle().clone();
    let milestones = host.milestones.clone();
    let config = host.config.clone();
    let config_dir = host.paths.config_dir.clone();
    let doc_store = host.doc_store.clone();
    let clipboard_slot = host.clipboard_slot.clone();
    let result = eframe::run_native(
        &host.identity.display_name,
        options,
        Box::new(move |cc| {
            *context.lock().expect("GUI context lock") = Some(cc.egui_ctx.clone());
            install_builtin_noto(&cc.egui_ctx);
            set_use_svg_icons(&cc.egui_ctx, true);
            ThemeController::default().sync(
                &cc.egui_ctx,
                ThemeMode::Dark,
                1.0,
                &egui::FontFamily::Proportional,
            );
            let boot_time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let (commands, mut incoming) = tokio::sync::mpsc::unbounded_channel();
            handle.spawn(async move {
                let mut sequence = 0_u64;
                while let Some(command) = incoming.recv().await {
                    sequence += 1;
                    let envelope = Envelope::new(
                        format!("v2-{boot_time}-{sequence}"),
                        ClientKind::Gui,
                        command,
                    );
                    let _ = core.dispatch(envelope).await;
                }
            });
            Ok(Box::new(app::EditorApp::new(
                state,
                quit,
                commands,
                Box::new(move || {
                    milestones.mark_gui_frame_ready();
                }),
                doc_store,
                clipboard_slot,
                &config,
                config_dir,
            )))
        }),
    );
    runtime.block_on(host.shutdown());
    Ok(result?)
}
