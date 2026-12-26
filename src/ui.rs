use crate::dialogs::{open_folder_in_file_manager, pick_folder_blocking};
use crate::manager::{DownloadManager, MoveDir, ValidationState};
use crate::model::{
    DownloadItem, DownloadStatus, ExecutionMode, ValidationResult, format_bytes, format_duration,
    format_speed, now_epoch_ms,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shadow, Stroke,
    StrokeKind, TextEdit, TextStyle, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

// ─── Amrit Palace Palette ────────────────────────────────────────────────────
const PARCHMENT: Color32 = Color32::from_rgb(216, 203, 184); // #d8cbb8 — Primary canvas & cards
const PARCHMENT_INPUT: Color32 = Color32::from_rgb(225, 214, 197); // Subtle lighter parchment for editable fields
const LINEN: Color32 = Color32::from_rgb(191, 180, 163); // #bfb4a3 — Secondary surface & layering
const WARM_STONE: Color32 = Color32::from_rgb(182, 171, 156); // #b6ab9c — 1px hairline dividers
const WALNUT: Color32 = Color32::from_rgb(151, 142, 129); // #978e81 — Subtle hints & muted captions
const ESPRESSO: Color32 = Color32::from_rgb(97, 91, 83); // #615b53 — Secondary readable body & metadata
const ONYX_WARM: Color32 = Color32::from_rgb(44, 44, 44); // #2c2c2c — Primary text, headings, dark fills
const MIDNIGHT_ROAST: Color32 = Color32::from_rgb(41, 38, 34); // #292622 — Dark header & log drawer surface
const SAFFRON_GLOW: Color32 = Color32::from_rgb(212, 150, 83); // #d49653 — Sole chromatic accent
const SAFFRON_DEEP: Color32 = Color32::from_rgb(148, 92, 34); // High-contrast spiced saffron for text on parchment
const RUST_ERROR: Color32 = Color32::from_rgb(146, 56, 40); // Warm muted rust for destructive/error actions

const FONT_SERIF: &str = "serif";
const FONT_SANS_BOLD: &str = "sans_bold";

fn font_serif(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_SERIF.into()))
}

fn font_sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_SANS_BOLD.into()))
}

fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

#[derive(Debug, Clone, Copy)]
enum FolderPickerTarget {
    DefaultDir,
    ConfirmModal,
}

#[derive(Debug, Clone, Copy)]
enum ReorderIcon {
    Top,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy)]
enum GhostStyle {
    PrimaryLight,
    SecondaryLight,
    DangerLight,
    OnDark,
}

struct PendingConfirm {
    info: ValidationResult,
    filename: String,
    dest_dir: String,
    insert_at_top: bool,
}

pub struct TetherustApp {
    manager: DownloadManager,
    url_input: String,
    pending_confirm: Option<PendingConfirm>,
    confirm_remove_id: Option<u64>,
    folder_rx: Option<(FolderPickerTarget, Receiver<Option<PathBuf>>)>,
}

impl TetherustApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx);
        Self {
            manager: DownloadManager::new(),
            url_input: String::new(),
            pending_confirm: None,
            confirm_remove_id: None,
            folder_rx: None,
        }
    }

    fn poll_folder_picker(&mut self) {
        let mut finished = false;
        if let Some((target, rx)) = &self.folder_rx {
            if let Ok(maybe_path) = rx.try_recv() {
                finished = true;
                if let Some(path) = maybe_path {
                    match target {
                        FolderPickerTarget::DefaultDir => {
                            self.manager.update_settings(|s| s.default_dir = path);
                        }
                        FolderPickerTarget::ConfirmModal => {
                            if let Some(confirm) = &mut self.pending_confirm {
                                confirm.dest_dir = path.to_string_lossy().to_string();
                            }
                        }
                    }
                }
            }
        }
        if finished {
            self.folder_rx = None;
        }
    }

    fn open_folder_picker(&mut self, target: FolderPickerTarget, initial: PathBuf) {
        if self.folder_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = pick_folder_blocking(&initial);
            let _ = tx.send(res);
        });
        self.folder_rx = Some((target, rx));
    }

    fn sync_validation_modal(&mut self) {
        let (validation, default_dir) = {
            let st = self.manager.state.lock().unwrap();
            (st.validation.clone(), st.settings.default_dir.clone())
        };

        if let ValidationState::Ready(info) = validation {
            let should_init = self
                .pending_confirm
                .as_ref()
                .map(|p| p.info.url != info.url)
                .unwrap_or(true);
            if should_init {
                self.pending_confirm = Some(PendingConfirm {
                    filename: info.filename.clone(),
                    dest_dir: default_dir.to_string_lossy().to_string(),
                    insert_at_top: false,
                    info,
                });
            }
        } else {
            self.pending_confirm = None;
        }
    }
}

impl eframe::App for TetherustApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_folder_picker();
        self.manager.tick();
        self.sync_validation_modal();

        let (settings, items, validation, wget_version, last_notice) = {
            let st = self.manager.state.lock().unwrap();
            (
                st.settings.clone(),
                st.items.clone(),
                st.validation.clone(),
                st.wget_version.clone(),
                st.last_notice.clone(),
            )
        };

        let needs_fast_repaint = matches!(validation, ValidationState::Checking(_))
            || self.folder_rx.is_some()
            || items.iter().any(|i| {
                matches!(
                    i.status,
                    DownloadStatus::Downloading
                        | DownloadStatus::Queued
                        | DownloadStatus::WaitingRetry { .. }
                )
            });

        if needs_fast_repaint {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // ─── Dark Editorial Header Bar (Midnight Roast) ──────────────────────
        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(MIDNIGHT_ROAST)
                    .inner_margin(Margin::symmetric(28, 15)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    // Whisper-weight serif wordmark
                    ui.label(
                        RichText::new("TETHERUST")
                            .font(font_serif(29.0))
                            .color(PARCHMENT),
                    );

                    // Subtle saffron decorative dot + version caption
                    draw_accent_dot(ui, SAFFRON_GLOW, 2.8);
                    ui.label(
                        RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                            .font(font_sans(12.5))
                            .color(WALNUT),
                    );

                    ui.add_space(4.0);
                    dark_vertical_rule(ui, 22.0);
                    ui.add_space(4.0);

                    // Execution mode text-link tabs
                    let mut mode = settings.mode;
                    if nav_tab_button(ui, "SERIE", mode == ExecutionMode::Serial).clicked() {
                        mode = ExecutionMode::Serial;
                    }
                    if nav_tab_button(ui, "PARALELO", mode == ExecutionMode::Parallel).clicked() {
                        mode = ExecutionMode::Parallel;
                    }
                    if mode != settings.mode {
                        self.manager.update_settings(|s| s.mode = mode);
                    }

                    if settings.mode == ExecutionMode::Parallel {
                        let mut max_p = settings.max_parallel;
                        ui.label(
                            RichText::new("MÁX")
                                .font(font_sans(12.5))
                                .color(WALNUT),
                        );
                        if dark_drag_value(ui, &mut max_p, 1..=8, 0.1, "").changed() {
                            self.manager.update_settings(|s| s.max_parallel = max_p);
                        }
                    }

                    ui.add_space(4.0);
                    dark_vertical_rule(ui, 22.0);
                    ui.add_space(4.0);

                    // Retry delay
                    let mut retry_s = settings.retry_delay_secs;
                    ui.label(
                        RichText::new("REINTENTO")
                            .font(font_sans(12.5))
                            .color(WALNUT),
                    );
                    if dark_drag_value_u64(ui, &mut retry_s, 3..=300, "s").changed() {
                        self.manager
                            .update_settings(|s| s.retry_delay_secs = retry_s);
                    }

                    ui.add_space(4.0);
                    dark_vertical_rule(ui, 22.0);
                    ui.add_space(4.0);

                    // Auto-resume checkbox
                    let mut auto_resume = settings.auto_resume_on_start;
                    if custom_checkbox(ui, &mut auto_resume, "AUTO-REANUDAR", true)
                        .on_hover_text("Retomar descargas activas automáticamente al abrir tetherust")
                        .changed()
                    {
                        self.manager
                            .update_settings(|s| s.auto_resume_on_start = auto_resume);
                    }

                    // Right side: folder selector
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        if ghost_button(ui, "CARPETA", GhostStyle::OnDark, true, Vec2::new(92.0, 32.0))
                            .on_hover_text(format!(
                                "Carpeta por defecto:\n{}",
                                settings.default_dir.display()
                            ))
                            .clicked()
                        {
                            self.open_folder_picker(
                                FolderPickerTarget::DefaultDir,
                                settings.default_dir.clone(),
                            );
                        }

                        let folder_short = settings
                            .default_dir
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| settings.default_dir.to_string_lossy().to_string());
                        ui.add(
                            egui::Label::new(
                                RichText::new(folder_short.to_uppercase())
                                    .font(font_sans(13.0))
                                    .color(WARM_STONE),
                            )
                            .truncate(),
                        );
                    });
                });
            });

        // ─── Editorial Footer Status Bar (Linen + Hairline Rule) ─────────────
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(LINEN)
                    .inner_margin(Margin::symmetric(28, 11)),
            )
            .show(ctx, |ui| {
                // Top 1px edge-to-edge hairline border
                let screen = ctx.screen_rect();
                let top_y = ui.max_rect().top() - 11.0;
                ui.painter().line_segment(
                    [Pos2::new(screen.left(), top_y), Pos2::new(screen.right(), top_y)],
                    Stroke::new(1.0, WARM_STONE),
                );

                let active_count = items.iter().filter(|i| i.status.is_active()).count();
                let queued_count = items
                    .iter()
                    .filter(|i| matches!(i.status, DownloadStatus::Queued))
                    .count();
                let retry_count = items
                    .iter()
                    .filter(|i| matches!(i.status, DownloadStatus::WaitingRetry { .. }))
                    .count();
                let completed_count = items.iter().filter(|i| i.status.is_finished()).count();
                let total_speed: f64 = items
                    .iter()
                    .filter(|i| i.status.is_active())
                    .map(|i| i.speed_bps)
                    .sum();

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;

                    ui.label(
                        RichText::new(format!(
                            "ACTIVAS: {}   ·   EN COLA: {}   ·   ESPERANDO RED: {}   ·   COMPLETADAS: {}",
                            active_count, queued_count, retry_count, completed_count
                        ))
                        .font(font_sans(13.0))
                        .color(ESPRESSO),
                    );

                    if total_speed > 1.0 {
                        light_vertical_rule(ui, 14.0);
                        draw_accent_dot(ui, SAFFRON_GLOW, 3.5);
                        ui.label(
                            RichText::new(format_speed(total_speed))
                                .font(font_bold(13.5))
                                .color(ONYX_WARM),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Ok(ver) = &wget_version {
                            ui.label(
                                RichText::new(ver)
                                    .font(font_sans(13.0))
                                    .color(ESPRESSO),
                            );
                        }
                        if let Some(notice) = &last_notice {
                            ui.label(
                                RichText::new(notice)
                                    .font(font_sans(13.0))
                                    .color(SAFFRON_DEEP),
                            );
                        }
                    });
                });
            });

        // ─── Main Parchment Editorial Canvas ─────────────────────────────────
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(PARCHMENT)
                    .inner_margin(Margin::symmetric(32, 26)),
            )
            .show(ctx, |ui| {
                if let Err(err) = &wget_version {
                    Frame::new()
                        .fill(LINEN)
                        .corner_radius(CornerRadius::ZERO)
                        .stroke(Stroke::new(1.0, RUST_ERROR))
                        .inner_margin(Margin::symmetric(18, 14))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "NO SE ENCONTRÓ WGET EN EL SISTEMA: {err}. Instalalo con: sudo apt install wget"
                                ))
                                .font(font_sans(14.0))
                                .color(RUST_ERROR),
                            );
                        });
                    ui.add_space(18.0);
                }

                // ─── URL Input Section ───────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new("NUEVA DESCARGA")
                            .font(font_sans(13.0))
                            .color(ESPRESSO),
                    );
                    draw_accent_dot(ui, SAFFRON_GLOW, 2.5);
                });

                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;

                    let is_checking = matches!(validation, ValidationState::Checking(_));
                    let btn_w = 152.0;
                    let input_w = (ui.available_width() - btn_w - 12.0).max(200.0);

                    let edit_resp = styled_text_input(
                        ui,
                        &mut self.url_input,
                        "Pegá el enlace de descarga y presioná Descargar...",
                        Vec2::new(input_w, 44.0),
                        !is_checking,
                    );

                    let submit_enter = edit_resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    let can_download = !is_checking
                        && !self.url_input.trim().is_empty()
                        && wget_version.is_ok();

                    let btn_label = if is_checking {
                        "VERIFICANDO..."
                    } else {
                        "DESCARGAR"
                    };

                    let btn_resp = ghost_button(
                        ui,
                        btn_label,
                        GhostStyle::PrimaryLight,
                        can_download,
                        Vec2::new(btn_w, 44.0),
                    );

                    if (btn_resp.clicked() || submit_enter) && can_download {
                        self.manager
                            .start_validation(self.url_input.trim().to_string());
                    }
                });

                if let ValidationState::Checking(url) = &validation {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        ui.add(egui::Spinner::new().size(16.0).color(SAFFRON_GLOW));
                        ui.label(
                            RichText::new(format!("Consultando cabeceras y tamaño de {url}..."))
                                .font(font_sans(14.0))
                                .color(ESPRESSO),
                        );
                    });
                }

                ui.add_space(22.0);
                hairline_rule(ui, WARM_STONE);
                ui.add_space(22.0);

                // ─── Queue Section Header & Bulk Controls ────────────────────
                if !items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("COLA DE DESCARGAS")
                                .font(font_serif(30.0))
                                .color(ONYX_WARM),
                        );
                        ui.add_space(6.0);
                        Frame::new()
                            .fill(LINEN)
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}", items.len()))
                                        .font(font_bold(13.0))
                                        .color(ONYX_WARM),
                                );
                            });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let has_completed = items.iter().any(|i| i.status.is_finished());

                            if ghost_button(
                                ui,
                                "LIMPIAR COMPLETADAS",
                                GhostStyle::SecondaryLight,
                                has_completed,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.clear_completed();
                            }
                            if ghost_button(
                                ui,
                                "PAUSAR TODO",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.pause_all();
                            }
                            if ghost_button(
                                ui,
                                "REANUDAR TODO",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.resume_all();
                            }
                        });
                    });

                    ui.add_space(14.0);
                }

                // ─── Queue List or Editorial Empty State ─────────────────────
                if items.is_empty() {
                    ui.add_space(44.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("COLA DE DESCARGAS")
                                .font(font_sans(13.0))
                                .color(ESPRESSO),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("SIN DESCARGAS EN LA COLA")
                                .font(font_serif(44.0))
                                .color(ONYX_WARM),
                        );
                        ui.add_space(14.0);

                        // Small signature saffron editorial accent bar
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(52.0, 2.0), Sense::hover());
                        ui.painter().rect_filled(bar_rect, CornerRadius::ZERO, SAFFRON_GLOW);

                        ui.add_space(16.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Pegá un enlace arriba y presioná Descargar para verificar su tamaño y agregarlo.\nSi se corta internet, tetherust guarda el progreso y reintenta automáticamente.",
                                )
                                .font(font_sans(15.0))
                                .color(ESPRESSO),
                            )
                            .wrap(),
                        );
                    });
                } else {
                    let total_items = items.len();
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (idx, item) in items.iter().enumerate() {
                                self.render_download_card(ui, idx, total_items, item);
                                ui.add_space(14.0);
                            }
                        });
                }
            });

        // Confirmation modal when URL validation succeeded
        self.render_confirmation_modal(ctx);

        // Validation error modal
        if let ValidationState::Error { url, message } = validation {
            dim_modal_backdrop(ctx, "error_backdrop");
            egui::Window::new("error_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(580.0)
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("ERROR AL VERIFICAR ENLACE")
                            .font(font_serif(28.0))
                            .color(ONYX_WARM),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("No se pudo verificar el archivo solicitado:")
                            .font(font_sans(14.5))
                            .color(RUST_ERROR),
                    );
                    ui.add_space(12.0);
                    hairline_rule(ui, WARM_STONE);
                    ui.add_space(12.0);

                    Frame::new()
                        .fill(MIDNIGHT_ROAST)
                        .corner_radius(CornerRadius::ZERO)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                ui.label(
                                    RichText::new(&message)
                                        .font(font_mono(13.0))
                                        .color(PARCHMENT),
                                );
                            });
                        });

                    ui.add_space(18.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if ghost_button(
                            ui,
                            "REINTENTAR",
                            GhostStyle::PrimaryLight,
                            true,
                            Vec2::new(124.0, 38.0),
                        )
                        .clicked()
                        {
                            self.manager.start_validation(url);
                        }
                        if ghost_button(
                            ui,
                            "CERRAR",
                            GhostStyle::SecondaryLight,
                            true,
                            Vec2::new(100.0, 38.0),
                        )
                        .clicked()
                        {
                            self.manager.clear_validation();
                        }
                    });
                });
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.manager.shutdown();
    }
}

impl TetherustApp {
    fn render_confirmation_modal(&mut self, ctx: &egui::Context) {
        let mut action: Option<bool> = None; // Some(true)=confirm, Some(false)=cancel
        let mut pick_dir: Option<PathBuf> = None;

        if let Some(confirm) = &mut self.pending_confirm {
            dim_modal_backdrop(ctx, "confirm_backdrop");
            egui::Window::new("confirm_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(620.0)
                .min_width(620.0)
                .frame(modal_frame())
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("CONFIRMAR DESCARGA")
                                .font(font_serif(30.0))
                                .color(ONYX_WARM),
                        );
                    });

                    ui.add_space(12.0);
                    hairline_rule(ui, WARM_STONE);
                    ui.add_space(14.0);

                    // Summary stats strip (Linen, sharp 0px corners)
                    Frame::new()
                        .fill(LINEN)
                        .corner_radius(CornerRadius::ZERO)
                        .stroke(Stroke::new(1.0, WARM_STONE))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("TAMAÑO TOTAL")
                                        .font(font_sans(13.0))
                                        .color(ESPRESSO),
                                );
                                ui.add_space(6.0);
                                let size_str = confirm
                                    .info
                                    .total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "Desconocido".to_string());
                                ui.label(
                                    RichText::new(size_str)
                                        .font(font_bold(17.0))
                                        .color(ONYX_WARM),
                                );

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if confirm.info.supports_resume {
                                        ui.label(
                                            RichText::new("SOPORTA REANUDACIÓN")
                                                .font(font_bold(13.0))
                                                .color(ONYX_WARM),
                                        );
                                        draw_accent_dot(ui, SAFFRON_GLOW, 3.5);
                                    } else {
                                        ui.label(
                                            RichText::new("REANUDACIÓN NO ANUNCIADA")
                                                .font(font_sans(13.0))
                                                .color(SAFFRON_DEEP),
                                        );
                                    }
                                });
                            });

                            if let Some(ct) = &confirm.info.content_type {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Tipo: {}   ·   HTTP {}",
                                        ct,
                                        confirm
                                            .info
                                            .http_status
                                            .map(|s| s.to_string())
                                            .unwrap_or_else(|| "?".to_string())
                                    ))
                                    .font(font_sans(13.0))
                                    .color(ESPRESSO),
                                );
                            }
                        });

                    ui.add_space(16.0);

                    egui::Grid::new("confirm_grid")
                        .num_columns(2)
                        .spacing([14.0, 12.0])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("ARCHIVO")
                                    .font(font_sans(13.0))
                                    .color(ESPRESSO),
                            );
                            styled_text_input(
                                ui,
                                &mut confirm.filename,
                                "Nombre de archivo",
                                Vec2::new(470.0, 36.0),
                                true,
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new("DESTINO")
                                    .font(font_sans(13.0))
                                    .color(ESPRESSO),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                styled_text_input(
                                    ui,
                                    &mut confirm.dest_dir,
                                    "Carpeta de destino",
                                    Vec2::new(362.0, 36.0),
                                    true,
                                );
                                if ghost_button(
                                    ui,
                                    "ELEGIR",
                                    GhostStyle::SecondaryLight,
                                    true,
                                    Vec2::new(98.0, 36.0),
                                )
                                .clicked()
                                {
                                    pick_dir = Some(PathBuf::from(&confirm.dest_dir));
                                }
                            });
                            ui.end_row();
                        });

                    ui.add_space(14.0);
                    custom_checkbox(
                        ui,
                        &mut confirm.insert_at_top,
                        "Agregar al principio de la cola (prioridad #1)",
                        false,
                    );

                    ui.add_space(10.0);
                    egui::CollapsingHeader::new(
                        RichText::new("VER CABECERAS HTTP (WGET --SPIDER)")
                            .font(font_sans(13.0))
                            .color(ESPRESSO),
                    )
                    .default_open(false)
                    .show(ui, |ui| {
                        Frame::new()
                            .fill(MIDNIGHT_ROAST)
                            .corner_radius(CornerRadius::ZERO)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                                    let text = confirm.info.raw_log.join("\n");
                                    ui.label(
                                        RichText::new(text)
                                            .font(font_mono(12.5))
                                            .color(PARCHMENT),
                                    );
                                });
                            });
                    });

                    ui.add_space(16.0);
                    hairline_rule(ui, WARM_STONE);
                    ui.add_space(14.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let can_start = !confirm.filename.trim().is_empty()
                            && !confirm.dest_dir.trim().is_empty();

                        if ghost_button(
                            ui,
                            "CONFIRMAR Y DESCARGAR",
                            GhostStyle::PrimaryLight,
                            can_start,
                            Vec2::new(220.0, 40.0),
                        )
                        .clicked()
                        {
                            action = Some(true);
                        }
                        if ghost_button(
                            ui,
                            "CANCELAR",
                            GhostStyle::SecondaryLight,
                            true,
                            Vec2::new(110.0, 40.0),
                        )
                        .clicked()
                        {
                            action = Some(false);
                        }
                    });
                });
        }

        if let Some(dir) = pick_dir {
            self.open_folder_picker(FolderPickerTarget::ConfirmModal, dir);
        }

        match action {
            Some(true) => {
                if let Some(confirm) = self.pending_confirm.take() {
                    self.manager.add_confirmed_download(
                        confirm.info.url,
                        confirm.filename,
                        PathBuf::from(confirm.dest_dir.trim()),
                        confirm.info.total_bytes,
                        confirm.info.supports_resume,
                        confirm.insert_at_top,
                    );
                    self.url_input.clear();
                }
            }
            Some(false) => {
                self.pending_confirm = None;
                self.manager.clear_validation();
            }
            None => {}
        }
    }

    fn render_download_card(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        total_items: usize,
        item: &DownloadItem,
    ) {
        let now = now_epoch_ms();
        let (status_label, status_text_color, dot_color) = match &item.status {
            DownloadStatus::Queued => ("EN COLA".to_string(), ESPRESSO, Some(WALNUT)),
            DownloadStatus::Downloading => {
                ("DESCARGANDO".to_string(), SAFFRON_DEEP, Some(SAFFRON_GLOW))
            }
            DownloadStatus::WaitingRetry {
                attempt,
                next_retry_epoch_ms,
                ..
            } => {
                let rem_secs = next_retry_epoch_ms.saturating_sub(now).div_ceil(1000);
                (
                    format!("SIN RED · REINTENTO #{attempt} EN {rem_secs}S"),
                    SAFFRON_DEEP,
                    Some(SAFFRON_GLOW),
                )
            }
            DownloadStatus::Paused => ("PAUSADA".to_string(), ESPRESSO, None),
            DownloadStatus::Completed => ("COMPLETADA".to_string(), ONYX_WARM, Some(ONYX_WARM)),
            DownloadStatus::Failed { .. } => ("ERROR".to_string(), RUST_ERROR, Some(RUST_ERROR)),
        };

        let is_active = item.status.is_active();
        let border_color = if is_active { ONYX_WARM } else { WARM_STONE };

        let card_resp = Frame::new()
            .fill(PARCHMENT)
            .corner_radius(CornerRadius::ZERO)
            .stroke(Stroke::new(1.0, border_color))
            .inner_margin(Margin::symmetric(24, 20))
            .show(ui, |ui| {
                // ─── Row 1: Rank, Filename, Status, Vector Reorder Controls ──
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    ui.label(
                        RichText::new(format!("{:02}", idx + 1))
                            .font(font_sans(14.0))
                            .color(WALNUT),
                    );
                    ui.label(
                        RichText::new(&item.filename)
                            .font(font_bold(16.5))
                            .color(ONYX_WARM),
                    );

                    ui.add_space(4.0);

                    if let Some(dc) = dot_color {
                        draw_accent_dot(ui, dc, 3.5);
                    }
                    ui.label(
                        RichText::new(&status_label)
                            .font(font_bold(13.0))
                            .color(status_text_color),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        if icon_reorder_button(ui, ReorderIcon::Down, idx + 1 < total_items)
                            .on_hover_text("Bajar prioridad")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Down);
                        }
                        if icon_reorder_button(ui, ReorderIcon::Up, idx > 0)
                            .on_hover_text("Subir prioridad")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Up);
                        }
                        if icon_reorder_button(ui, ReorderIcon::Top, idx > 0)
                            .on_hover_text("Mover al principio de la cola")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Top);
                        }
                    });
                });

                ui.add_space(14.0);

                // ─── Row 2: Editorial Progress Metadata + Sharp Hairline Track ──
                let frac = item.progress_fraction();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    if let Some(total) = item.total_bytes.filter(|&t| t > 0) {
                        ui.label(
                            RichText::new(format!("{:.1}%", frac * 100.0))
                                .font(font_bold(15.0))
                                .color(ONYX_WARM),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} / {}",
                                format_bytes(item.downloaded_bytes),
                                format_bytes(total)
                            ))
                            .font(font_sans(14.0))
                            .color(ESPRESSO),
                        );
                    } else {
                        ui.label(
                            RichText::new(format_bytes(item.downloaded_bytes))
                                .font(font_bold(15.0))
                                .color(ONYX_WARM),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if is_active {
                            if let Some(eta) = item.eta_secs {
                                ui.label(
                                    RichText::new(format!("ETA {}", format_duration(eta)))
                                        .font(font_sans(14.0))
                                        .color(ESPRESSO),
                                );
                                ui.label(
                                    RichText::new("·")
                                        .font(font_sans(14.0))
                                        .color(WALNUT),
                                );
                            }
                            ui.label(
                                RichText::new(format_speed(item.speed_bps))
                                    .font(font_bold(14.0))
                                    .color(SAFFRON_DEEP),
                            );
                        }
                    });
                });

                ui.add_space(8.0);

                let bar_color = match item.status {
                    DownloadStatus::Downloading => SAFFRON_GLOW,
                    DownloadStatus::Completed => ONYX_WARM,
                    DownloadStatus::WaitingRetry { .. } => SAFFRON_GLOW.gamma_multiply(0.75),
                    DownloadStatus::Failed { .. } => RUST_ERROR,
                    DownloadStatus::Paused | DownloadStatus::Queued => WALNUT,
                };
                editorial_progress_bar(ui, frac, bar_color);

                ui.add_space(12.0);

                // ─── Row 3: Destination Path + Retry Detail ──────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(item.dest_dir.to_string_lossy().as_ref())
                            .font(font_sans(13.5))
                            .color(ESPRESSO),
                    );
                    if let DownloadStatus::WaitingRetry { last_error, .. } = &item.status {
                        ui.label(RichText::new("·").font(font_sans(13.5)).color(WALNUT));
                        ui.label(
                            RichText::new(last_error)
                                .font(font_sans(13.5))
                                .color(SAFFRON_DEEP),
                        );
                    }
                    if let DownloadStatus::Failed { reason } = &item.status {
                        ui.label(RichText::new("·").font(font_sans(13.5)).color(WALNUT));
                        ui.label(
                            RichText::new(reason)
                                .font(font_sans(13.5))
                                .color(RUST_ERROR),
                        );
                    }
                });

                ui.add_space(14.0);
                hairline_rule(ui, WARM_STONE.gamma_multiply(0.75));
                ui.add_space(12.0);

                // ─── Row 4: Ghost Outlined Action Buttons ────────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    match item.status {
                        DownloadStatus::Downloading | DownloadStatus::Queued => {
                            if ghost_button(
                                ui,
                                "PAUSAR",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::WaitingRetry { .. } => {
                            if ghost_button(
                                ui,
                                "REINTENTAR AHORA",
                                GhostStyle::PrimaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.resume_item(item.id);
                            }
                            if ghost_button(
                                ui,
                                "PAUSAR",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::Paused | DownloadStatus::Failed { .. } => {
                            if ghost_button(
                                ui,
                                "REANUDAR",
                                GhostStyle::PrimaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.manager.resume_item(item.id);
                            }
                        }
                        DownloadStatus::Completed => {}
                    }

                    let log_label = if item.show_logs {
                        format!("OCULTAR LOGS ({})", item.logs.len())
                    } else {
                        format!("LOGS ({})", item.logs.len())
                    };
                    if ghost_button(
                        ui,
                        &log_label,
                        GhostStyle::SecondaryLight,
                        true,
                        Vec2::new(0.0, 34.0),
                    )
                    .clicked()
                    {
                        self.manager.toggle_logs(item.id);
                    }

                    if ghost_button(
                        ui,
                        "ABRIR CARPETA",
                        GhostStyle::SecondaryLight,
                        true,
                        Vec2::new(0.0, 34.0),
                    )
                    .clicked()
                    {
                        open_folder_in_file_manager(&item.dest_dir);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if self.confirm_remove_id == Some(item.id) {
                            if ghost_button(
                                ui,
                                "CANCELAR",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .clicked()
                            {
                                self.confirm_remove_id = None;
                            }
                            if ghost_button(
                                ui,
                                "BORRAR ARCHIVO",
                                GhostStyle::DangerLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .on_hover_text("Quitar de la lista y eliminar el archivo del disco")
                            .clicked()
                            {
                                self.manager.remove_item(item.id, true);
                                self.confirm_remove_id = None;
                            }
                            if ghost_button(
                                ui,
                                "SOLO QUITAR",
                                GhostStyle::SecondaryLight,
                                true,
                                Vec2::new(0.0, 34.0),
                            )
                            .on_hover_text("Quitar de la lista conservando el archivo en disco")
                            .clicked()
                            {
                                self.manager.remove_item(item.id, false);
                                self.confirm_remove_id = None;
                            }
                        } else if ghost_button(
                            ui,
                            "QUITAR",
                            GhostStyle::DangerLight,
                            true,
                            Vec2::new(0.0, 34.0),
                        )
                        .clicked()
                        {
                            self.confirm_remove_id = Some(item.id);
                        }
                    });
                });

                // ─── Collapsible Verbose Wget Log Drawer (Midnight Roast) ────
                if item.show_logs {
                    ui.add_space(14.0);
                    Frame::new()
                        .fill(MIDNIGHT_ROAST)
                        .corner_radius(CornerRadius::ZERO)
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("SALIDA VERBOSE DE WGET")
                                        .font(font_sans(12.5))
                                        .color(WALNUT),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ghost_button(
                                        ui,
                                        "COPIAR",
                                        GhostStyle::OnDark,
                                        true,
                                        Vec2::new(76.0, 26.0),
                                    )
                                    .clicked()
                                    {
                                        let all: String = item
                                            .logs
                                            .iter()
                                            .cloned()
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        ui.ctx().copy_text(all);
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            ScrollArea::vertical()
                                .id_salt(("logs", item.id))
                                .max_height(170.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    if item.logs.is_empty() {
                                        ui.label(
                                            RichText::new("(sin salida todavía)")
                                                .font(font_mono(13.0))
                                                .color(WALNUT),
                                        );
                                    } else {
                                        for line in &item.logs {
                                            ui.label(
                                                RichText::new(line)
                                                    .font(font_mono(13.0))
                                                    .color(PARCHMENT),
                                            );
                                        }
                                    }
                                });
                        });
                }
            });

        // Subtle left saffron editorial bar on actively downloading card
        if is_active {
            let rect = card_resp.response.rect;
            let accent_bar = Rect::from_min_max(
                rect.left_top(),
                Pos2::new(rect.left() + 3.0, rect.bottom()),
            );
            ui.painter()
                .rect_filled(accent_bar, CornerRadius::ZERO, SAFFRON_GLOW);
        }
    }
}

// ─── Custom Amrit Palace Widgets ─────────────────────────────────────────────

fn ghost_button(
    ui: &mut egui::Ui,
    label: &str,
    style: GhostStyle,
    enabled: bool,
    min_size: Vec2,
) -> Response {
    let font_id = font_sans(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, Color32::WHITE);
    let pad = Vec2::new(16.0, 8.0);
    let desired = Vec2::new(
        (galley.size().x + pad.x * 2.0).max(min_size.x),
        (galley.size().y + pad.y * 2.0).max(min_size.y),
    );

    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();

        let (fill, border, text_color) = match style {
            GhostStyle::PrimaryLight => {
                if !enabled {
                    (Color32::TRANSPARENT, WARM_STONE, WALNUT)
                } else if pressed {
                    (MIDNIGHT_ROAST, MIDNIGHT_ROAST, PARCHMENT)
                } else if hovered {
                    (ONYX_WARM, ONYX_WARM, PARCHMENT)
                } else {
                    (Color32::TRANSPARENT, ONYX_WARM, ONYX_WARM)
                }
            }
            GhostStyle::SecondaryLight => {
                if !enabled {
                    (
                        Color32::TRANSPARENT,
                        WARM_STONE.gamma_multiply(0.65),
                        WALNUT,
                    )
                } else if pressed {
                    (ONYX_WARM, ONYX_WARM, PARCHMENT)
                } else if hovered {
                    (LINEN, ONYX_WARM, ONYX_WARM)
                } else {
                    (Color32::TRANSPARENT, WARM_STONE, ONYX_WARM)
                }
            }
            GhostStyle::DangerLight => {
                if !enabled {
                    (Color32::TRANSPARENT, WARM_STONE, WALNUT)
                } else if pressed {
                    (RUST_ERROR, RUST_ERROR, PARCHMENT)
                } else if hovered {
                    (Color32::from_rgb(208, 189, 170), RUST_ERROR, RUST_ERROR)
                } else {
                    (Color32::TRANSPARENT, WARM_STONE, RUST_ERROR)
                }
            }
            GhostStyle::OnDark => {
                if !enabled {
                    (Color32::TRANSPARENT, ESPRESSO, ESPRESSO)
                } else if pressed {
                    (PARCHMENT, PARCHMENT, MIDNIGHT_ROAST)
                } else if hovered {
                    (Color32::from_rgb(58, 54, 48), PARCHMENT, PARCHMENT)
                } else {
                    (Color32::TRANSPARENT, WARM_STONE, PARCHMENT)
                }
            }
        };

        let stroke_w = if matches!(style, GhostStyle::PrimaryLight) && enabled {
            1.25
        } else {
            1.0
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(3),
            fill,
            Stroke::new(stroke_w, border),
            StrokeKind::Inside,
        );

        let text_pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        let text_galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), font_sans(13.5), text_color);
        painter.galley(text_pos, text_galley, text_color);
    }

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn nav_tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> Response {
    let font_id = font_sans(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), PARCHMENT);
    let desired = Vec2::new(galley.size().x + 8.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let text_color = if active || hovered {
            PARCHMENT
        } else {
            WALNUT
        };

        let painter = ui.painter();
        let text_galley = painter.layout_no_wrap(label.to_string(), font_id, text_color);
        let text_pos = Pos2::new(
            rect.center().x - text_galley.size().x * 0.5,
            rect.center().y - text_galley.size().y * 0.5 - 1.0,
        );
        painter.galley(text_pos, text_galley, text_color);

        if active {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 4.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
                ],
                Stroke::new(1.5, SAFFRON_GLOW),
            );
        } else if hovered {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 4.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
                ],
                Stroke::new(1.0, WARM_STONE.gamma_multiply(0.5)),
            );
        }
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn custom_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str, on_dark: bool) -> Response {
    let font_id = font_sans(if on_dark { 13.0 } else { 14.5 });
    let text_color = if on_dark { PARCHMENT } else { ONYX_WARM };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), text_color);
    let box_size = 16.0;
    let gap = 9.0;
    let desired = Vec2::new(box_size + gap + galley.size().x + 4.0, 28.0);

    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let box_rect = Rect::from_center_size(
            Pos2::new(rect.left() + box_size * 0.5, rect.center().y),
            Vec2::splat(box_size),
        );

        let (border, fill, check_color) = if on_dark {
            (
                if *checked {
                    SAFFRON_GLOW
                } else if hovered {
                    PARCHMENT
                } else {
                    WALNUT
                },
                Color32::TRANSPARENT,
                SAFFRON_GLOW,
            )
        } else {
            (
                if *checked || hovered {
                    ONYX_WARM
                } else {
                    WARM_STONE
                },
                if *checked {
                    ONYX_WARM
                } else {
                    PARCHMENT_INPUT
                },
                PARCHMENT,
            )
        };

        let painter = ui.painter();
        painter.rect(
            box_rect,
            CornerRadius::same(3),
            fill,
            Stroke::new(1.1, border),
            StrokeKind::Inside,
        );

        if *checked {
            let p1 = Pos2::new(box_rect.left() + 3.5, box_rect.center().y + 0.5);
            let p2 = Pos2::new(box_rect.center().x - 1.0, box_rect.bottom() - 4.0);
            let p3 = Pos2::new(box_rect.right() - 3.2, box_rect.top() + 4.2);
            painter.line_segment([p1, p2], Stroke::new(1.6, check_color));
            painter.line_segment([p2, p3], Stroke::new(1.6, check_color));
        }

        let label_color = if on_dark && !hovered && !*checked {
            WARM_STONE
        } else {
            text_color
        };
        let text_galley = painter.layout_no_wrap(label.to_string(), font_id, label_color);
        let text_pos = Pos2::new(
            box_rect.right() + gap,
            rect.center().y - text_galley.size().y * 0.5,
        );
        painter.galley(text_pos, text_galley, label_color);
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn icon_reorder_button(ui: &mut egui::Ui, icon: ReorderIcon, enabled: bool) -> Response {
    let size = Vec2::splat(30.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    if ui.is_rect_visible(rect) {
        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();

        let (fill, border, fg) = if !enabled {
            (
                Color32::TRANSPARENT,
                WARM_STONE.gamma_multiply(0.5),
                WARM_STONE,
            )
        } else if pressed {
            (ONYX_WARM, ONYX_WARM, PARCHMENT)
        } else if hovered {
            (LINEN, ONYX_WARM, ONYX_WARM)
        } else {
            (Color32::TRANSPARENT, WARM_STONE, ONYX_WARM)
        };

        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(3),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );

        let c = rect.center();
        let stroke = Stroke::new(1.3, fg);
        match icon {
            ReorderIcon::Top => {
                // Horizontal bar on top
                painter.line_segment(
                    [Pos2::new(c.x - 5.0, c.y - 5.0), Pos2::new(c.x + 5.0, c.y - 5.0)],
                    stroke,
                );
                // Up arrow stem + chevron
                painter.line_segment(
                    [Pos2::new(c.x, c.y - 2.0), Pos2::new(c.x, c.y + 5.5)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 4.0, c.y + 1.5), Pos2::new(c.x, c.y - 2.5)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x + 4.0, c.y + 1.5), Pos2::new(c.x, c.y - 2.5)],
                    stroke,
                );
            }
            ReorderIcon::Up => {
                painter.line_segment(
                    [Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y + 5.0)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 4.2, c.y - 0.5), Pos2::new(c.x, c.y - 4.8)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x + 4.2, c.y - 0.5), Pos2::new(c.x, c.y - 4.8)],
                    stroke,
                );
            }
            ReorderIcon::Down => {
                painter.line_segment(
                    [Pos2::new(c.x, c.y - 5.0), Pos2::new(c.x, c.y + 4.5)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x - 4.2, c.y + 0.5), Pos2::new(c.x, c.y + 4.8)],
                    stroke,
                );
                painter.line_segment(
                    [Pos2::new(c.x + 4.2, c.y + 0.5), Pos2::new(c.x, c.y + 4.8)],
                    stroke,
                );
            }
        }
    }

    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn styled_text_input(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: &str,
    size: Vec2,
    interactive: bool,
) -> Response {
    ui.scope(|ui| {
        let visuals = &mut ui.visuals_mut();
        visuals.extreme_bg_color = PARCHMENT_INPUT;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, WARM_STONE);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ESPRESSO);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
        visuals.selection.stroke = Stroke::new(1.25, ONYX_WARM);

        let v_pad = ((size.y - 20.0) * 0.5).clamp(6.0, 14.0) as i8;
        ui.add_sized(
            size,
            TextEdit::singleline(text)
                .font(font_sans(15.0))
                .text_color(ONYX_WARM)
                .hint_text(RichText::new(hint).font(font_sans(15.0)).color(WALNUT))
                .margin(Margin::symmetric(14, v_pad))
                .interactive(interactive),
        )
    })
    .inner
}

fn dark_drag_value(
    ui: &mut egui::Ui,
    value: &mut usize,
    range: std::ops::RangeInclusive<usize>,
    speed: f64,
    suffix: &str,
) -> Response {
    ui.scope(|ui| {
        apply_dark_input_visuals(ui);
        let mut dv = egui::DragValue::new(value).range(range).speed(speed);
        if !suffix.is_empty() {
            dv = dv.suffix(suffix);
        }
        ui.add_sized([48.0, 28.0], dv)
    })
    .inner
}

fn dark_drag_value_u64(
    ui: &mut egui::Ui,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    suffix: &str,
) -> Response {
    ui.scope(|ui| {
        apply_dark_input_visuals(ui);
        ui.add_sized(
            [56.0, 28.0],
            egui::DragValue::new(value).range(range).suffix(suffix),
        )
    })
    .inner
}

fn apply_dark_input_visuals(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(PARCHMENT);
    v.extreme_bg_color = Color32::from_rgb(54, 50, 45);
    v.widgets.inactive.bg_fill = Color32::from_rgb(54, 50, 45);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(54, 50, 45);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, ESPRESSO);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, PARCHMENT);
    v.widgets.inactive.corner_radius = CornerRadius::same(3);
    v.widgets.hovered.bg_fill = Color32::from_rgb(66, 61, 55);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(66, 61, 55);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, SAFFRON_GLOW);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, PARCHMENT);
    v.widgets.hovered.corner_radius = CornerRadius::same(3);
    v.widgets.active.bg_fill = Color32::from_rgb(66, 61, 55);
    v.widgets.active.bg_stroke = Stroke::new(1.0, SAFFRON_GLOW);
    v.widgets.active.fg_stroke = Stroke::new(1.0, PARCHMENT);
}

fn editorial_progress_bar(ui: &mut egui::Ui, fraction: f32, fill_color: Color32) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        // Sharp 0px track in Linen
        painter.rect_filled(rect, CornerRadius::ZERO, LINEN);

        let clamped = fraction.clamp(0.0, 1.0);
        if clamped > 0.0 {
            let fill_w = (rect.width() * clamped).max(2.0);
            let fill_rect =
                Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            painter.rect_filled(fill_rect, CornerRadius::ZERO, fill_color);
        }
    }
}

fn hairline_rule(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.center().y),
                Pos2::new(rect.right(), rect.center().y),
            ],
            Stroke::new(1.0, color),
        );
    }
}

fn dark_vertical_rule(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                Pos2::new(rect.center().x, rect.top()),
                Pos2::new(rect.center().x, rect.bottom()),
            ],
            Stroke::new(1.0, Color32::from_rgb(68, 63, 57)),
        );
    }
}

fn light_vertical_rule(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                Pos2::new(rect.center().x, rect.top()),
                Pos2::new(rect.center().x, rect.bottom()),
            ],
            Stroke::new(1.0, WARM_STONE),
        );
    }
}

fn draw_accent_dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 2.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), radius, color);
    }
}

fn modal_frame() -> Frame {
    Frame::new()
        .fill(PARCHMENT)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(1.0, ONYX_WARM))
        .shadow(Shadow::NONE)
        .inner_margin(Margin::symmetric(28, 24))
}

fn dim_modal_backdrop(ctx: &egui::Context, id: &str) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(
                rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(41, 38, 34, 155),
            );
        });
}

// ─── Fonts & Theme Setup ─────────────────────────────────────────────────────

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "dm_sans_medium".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/DMSans-Medium.ttf"
        ))),
    );
    fonts.font_data.insert(
        "dm_sans_bold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/DMSans-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "cormorant_light".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/CormorantGaramond-Light.ttf"
        ))),
    );

    // Primary UI proportional font: DM Sans Medium (weight 500)
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "dm_sans_medium".to_owned());

    // Bold sans family: DM Sans Bold (weight 700)
    fonts.families.insert(
        FontFamily::Name(FONT_SANS_BOLD.into()),
        vec!["dm_sans_bold".to_owned(), "dm_sans_medium".to_owned()],
    );

    // Whisper-weight editorial display serif: Cormorant Garamond Light (weight 300)
    fonts.families.insert(
        FontFamily::Name(FONT_SERIF.into()),
        vec!["cormorant_light".to_owned(), "dm_sans_medium".to_owned()],
    );

    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles.insert(TextStyle::Small, font_sans(13.0));
    style.text_styles.insert(TextStyle::Body, font_sans(15.0));
    style
        .text_styles
        .insert(TextStyle::Button, font_sans(13.5));
    style
        .text_styles
        .insert(TextStyle::Heading, font_serif(28.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, font_mono(13.0));

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size = Vec2::new(40.0, 32.0);
    style.spacing.scroll.bar_width = 7.0;

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = PARCHMENT;
    visuals.window_fill = PARCHMENT;
    visuals.window_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.override_text_color = Some(ONYX_WARM);
    visuals.extreme_bg_color = PARCHMENT_INPUT;
    visuals.faint_bg_color = LINEN;
    visuals.selection.bg_fill = SAFFRON_GLOW.gamma_multiply(0.38);
    visuals.selection.stroke = Stroke::new(1.25, ONYX_WARM);

    visuals.widgets.noninteractive.bg_fill = PARCHMENT;
    visuals.widgets.noninteractive.weak_bg_fill = PARCHMENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, WARM_STONE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;

    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, WARM_STONE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = LINEN;
    visuals.widgets.hovered.weak_bg_fill = LINEN;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = ONYX_WARM;
    visuals.widgets.active.weak_bg_fill = ONYX_WARM;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ONYX_WARM);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, PARCHMENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);
    visuals.widgets.active.expansion = 0.0;

    style.visuals = visuals;
    ctx.set_style(style);
}
