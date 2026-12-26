use crate::dialogs::{open_folder_in_file_manager, pick_folder_blocking};
use crate::manager::{DownloadManager, MoveDir, ValidationState};
use crate::model::{
    DownloadItem, DownloadStatus, ExecutionMode, ValidationResult, format_bytes, format_duration,
    format_speed, now_epoch_ms,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, ProgressBar, RichText,
    ScrollArea, Stroke, TextEdit, Vec2,
};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

const BG_BASE: Color32 = Color32::from_rgb(17, 19, 24);
const BG_PANEL: Color32 = Color32::from_rgb(24, 27, 35);
const BG_CARD: Color32 = Color32::from_rgb(29, 33, 43);
const BG_LOG: Color32 = Color32::from_rgb(13, 15, 20);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(46, 52, 68);
const ACCENT: Color32 = Color32::from_rgb(224, 108, 58);
const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
const RED: Color32 = Color32::from_rgb(248, 113, 113);
const MUTED: Color32 = Color32::from_rgb(148, 158, 178);

#[derive(Debug, Clone, Copy)]
enum FolderPickerTarget {
    DefaultDir,
    ConfirmModal,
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

        // Top bar
        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(16, 12))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("tetherust")
                            .font(FontId::proportional(20.0))
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .small()
                            .color(ACCENT),
                    );

                    ui.separator();

                    let mut mode = settings.mode;
                    ui.selectable_value(&mut mode, ExecutionMode::Serial, "Serie");
                    ui.selectable_value(&mut mode, ExecutionMode::Parallel, "Paralelo");
                    if mode != settings.mode {
                        self.manager.update_settings(|s| s.mode = mode);
                    }

                    if settings.mode == ExecutionMode::Parallel {
                        let mut max_p = settings.max_parallel;
                        ui.label(RichText::new("Máx:").color(MUTED));
                        if ui
                            .add(egui::DragValue::new(&mut max_p).range(1..=8).speed(0.1))
                            .changed()
                        {
                            self.manager.update_settings(|s| s.max_parallel = max_p);
                        }
                    }

                    ui.separator();

                    let mut retry_s = settings.retry_delay_secs;
                    ui.label(RichText::new("Reintento:").color(MUTED));
                    if ui
                        .add(
                            egui::DragValue::new(&mut retry_s)
                                .range(3..=300)
                                .suffix("s"),
                        )
                        .changed()
                    {
                        self.manager
                            .update_settings(|s| s.retry_delay_secs = retry_s);
                    }

                    ui.separator();

                    let mut auto_resume = settings.auto_resume_on_start;
                    if ui
                        .checkbox(&mut auto_resume, "Auto-reanudar")
                        .on_hover_text("Retomar descargas activas automáticamente al abrir tetherust")
                        .changed()
                    {
                        self.manager
                            .update_settings(|s| s.auto_resume_on_start = auto_resume);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button("Carpeta...")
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
                        ui.label(RichText::new(folder_short).small().color(MUTED));
                    });
                });
            });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(16, 8))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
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
                    ui.label(
                        RichText::new(format!(
                            "Activas: {}  ·  En cola: {}  ·  Esperando red: {}  ·  Completadas: {}",
                            active_count, queued_count, retry_count, completed_count
                        ))
                        .small()
                        .color(MUTED),
                    );

                    if total_speed > 1.0 {
                        ui.separator();
                        ui.label(
                            RichText::new(format_speed(total_speed))
                                .small()
                                .strong()
                                .color(ACCENT),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Ok(ver) = &wget_version {
                            ui.label(RichText::new(ver).small().color(MUTED));
                        }
                        if let Some(notice) = &last_notice {
                            ui.label(RichText::new(notice).small().color(AMBER));
                        }
                    });
                });
            });

        // Main central panel
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_BASE).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                if let Err(err) = &wget_version {
                    Frame::new()
                        .fill(Color32::from_rgb(64, 24, 24))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "No se encontró wget en el sistema: {err}. Instalalo con: sudo apt install wget"
                                ))
                                .color(RED),
                            );
                        });
                    ui.add_space(10.0);
                }

                // URL Input bar
                Frame::new()
                    .fill(BG_PANEL)
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let is_checking = matches!(validation, ValidationState::Checking(_));
                            let edit_resp = ui.add_sized(
                                [ui.available_width() - 120.0, 32.0],
                                TextEdit::singleline(&mut self.url_input)
                                    .hint_text("Pegá el link de descarga y presioná Validar...")
                                    .interactive(!is_checking),
                            );

                            let submit_enter = edit_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter));

                            let can_validate = !is_checking
                                && !self.url_input.trim().is_empty()
                                && wget_version.is_ok();

                            let btn = egui::Button::new(
                                RichText::new(if is_checking { "Validando..." } else { "Validar" })
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(if can_validate { ACCENT } else { BORDER_SUBTLE })
                            .min_size(Vec2::new(108.0, 32.0));

                            if (ui.add_enabled(can_validate, btn).clicked() || submit_enter)
                                && can_validate
                            {
                                self.manager
                                    .start_validation(self.url_input.trim().to_string());
                            }
                        });

                        if let ValidationState::Checking(url) = &validation {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(format!(
                                        "Consultando cabeceras y tamaño de {url}..."
                                    ))
                                    .small()
                                    .color(MUTED),
                                );
                            });
                        }
                    });

                ui.add_space(12.0);

                // Queue toolbar
                if !items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Cola de descargas ({})", items.len()))
                                .strong()
                                .color(Color32::WHITE),
                        );

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let has_completed = items.iter().any(|i| i.status.is_finished());
                            if ui
                                .add_enabled(has_completed, egui::Button::new("Limpiar completadas"))
                                .clicked()
                            {
                                self.manager.clear_completed();
                            }
                            if ui.button("Pausar todo").clicked() {
                                self.manager.pause_all();
                            }
                            if ui.button("Reanudar todo").clicked() {
                                self.manager.resume_all();
                            }
                        });
                    });
                    ui.add_space(8.0);
                }

                // Queue list or empty state
                if items.is_empty() {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No hay descargas en la cola")
                                .font(FontId::proportional(17.0))
                                .color(Color32::from_rgb(200, 206, 220)),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "Pegá un enlace arriba para verificar su tamaño y agregarlo.\nSi se corta internet, tetherust guarda el progreso y reintenta automáticamente.",
                            )
                            .color(MUTED),
                        );
                    });
                } else {
                    let total_items = items.len();
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for (idx, item) in items.iter().enumerate() {
                                self.render_download_card(ui, idx, total_items, item);
                                ui.add_space(8.0);
                            }
                        });
                }
            });

        // Confirmation modal when URL validation succeeded
        self.render_confirmation_modal(ctx);

        // Validation error modal
        if let ValidationState::Error { url, message } = validation {
            egui::Window::new("Error al validar enlace")
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(540.0)
                .show(ctx, |ui| {
                    ui.label(RichText::new("No se pudo validar el archivo:").strong().color(RED));
                    ui.add_space(6.0);
                    ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(&mut message.clone())
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Reintentar").clicked() {
                            self.manager.start_validation(url);
                        }
                        if ui.button("Cerrar").clicked() {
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
            egui::Window::new("Confirmar descarga")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(560.0)
                .min_width(560.0)
                .show(ctx, |ui| {
                    ui.add_space(4.0);

                    // Summary stats box
                    Frame::new()
                        .fill(BG_CARD)
                        .corner_radius(CornerRadius::same(8))
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Tamaño total:").color(MUTED));
                                let size_str = confirm
                                    .info
                                    .total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "Desconocido".to_string());
                                ui.label(
                                    RichText::new(size_str)
                                        .font(FontId::proportional(16.0))
                                        .strong()
                                        .color(Color32::WHITE),
                                );

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if confirm.info.supports_resume {
                                        ui.label(
                                            RichText::new("Soporta reanudación")
                                                .small()
                                                .strong()
                                                .color(GREEN),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Reanudación no anunciada")
                                                .small()
                                                .color(AMBER),
                                        );
                                    }
                                });
                            });

                            if let Some(ct) = &confirm.info.content_type {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Tipo: {}  ·  HTTP {}",
                                        ct,
                                        confirm
                                            .info
                                            .http_status
                                            .map(|s| s.to_string())
                                            .unwrap_or_else(|| "?".to_string())
                                    ))
                                    .small()
                                    .color(MUTED),
                                );
                            }
                        });

                    ui.add_space(10.0);

                    egui::Grid::new("confirm_grid")
                        .num_columns(2)
                        .spacing([10.0, 8.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Archivo:").color(MUTED));
                            ui.add_sized(
                                [430.0, 26.0],
                                TextEdit::singleline(&mut confirm.filename),
                            );
                            ui.end_row();

                            ui.label(RichText::new("Destino:").color(MUTED));
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [346.0, 26.0],
                                    TextEdit::singleline(&mut confirm.dest_dir),
                                );
                                if ui.button("Elegir...").clicked() {
                                    pick_dir = Some(PathBuf::from(&confirm.dest_dir));
                                }
                            });
                            ui.end_row();
                        });

                    ui.add_space(8.0);
                    ui.checkbox(
                        &mut confirm.insert_at_top,
                        "Agregar al principio de la cola (prioridad #1)",
                    );

                    ui.add_space(6.0);
                    egui::CollapsingHeader::new("Ver cabeceras HTTP (wget --spider)")
                        .default_open(false)
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                                let text = confirm.info.raw_log.join("\n");
                                ui.label(
                                    RichText::new(text)
                                        .font(FontId::monospace(11.0))
                                        .color(MUTED),
                                );
                            });
                        });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_start = !confirm.filename.trim().is_empty()
                            && !confirm.dest_dir.trim().is_empty();
                        let start_btn = egui::Button::new(
                            RichText::new("Confirmar y descargar")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(if can_start { ACCENT } else { BORDER_SUBTLE })
                        .min_size(Vec2::new(170.0, 32.0));

                        if ui.add_enabled(can_start, start_btn).clicked() {
                            action = Some(true);
                        }
                        if ui
                            .add(egui::Button::new("Cancelar").min_size(Vec2::new(90.0, 32.0)))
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
        let (status_label, status_color) = match &item.status {
            DownloadStatus::Queued => ("En cola".to_string(), MUTED),
            DownloadStatus::Downloading => ("Descargando".to_string(), ACCENT),
            DownloadStatus::WaitingRetry {
                attempt,
                next_retry_epoch_ms,
                ..
            } => {
                let rem_secs = next_retry_epoch_ms.saturating_sub(now).div_ceil(1000);
                (
                    format!("Sin red · reintento #{attempt} en {rem_secs}s"),
                    AMBER,
                )
            }
            DownloadStatus::Paused => ("Pausada".to_string(), Color32::from_rgb(130, 145, 175)),
            DownloadStatus::Completed => ("Completada".to_string(), GREEN),
            DownloadStatus::Failed { .. } => ("Error".to_string(), RED),
        };

        Frame::new()
            .fill(BG_CARD)
            .corner_radius(CornerRadius::same(10))
            .stroke(Stroke::new(
                1.0,
                if item.status.is_active() {
                    ACCENT.gamma_multiply(0.6)
                } else {
                    BORDER_SUBTLE
                },
            ))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                // Header row: #rank, filename, status pill, reorder buttons
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("#{}", idx + 1))
                            .strong()
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new(&item.filename)
                            .strong()
                            .color(Color32::WHITE),
                    );
                    ui.label(RichText::new("·").color(MUTED));
                    ui.label(RichText::new(&status_label).small().strong().color(status_color));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(idx + 1 < total_items, egui::Button::new("↓").small())
                            .on_hover_text("Bajar prioridad")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Down);
                        }
                        if ui
                            .add_enabled(idx > 0, egui::Button::new("↑").small())
                            .on_hover_text("Subir prioridad")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Up);
                        }
                        if ui
                            .add_enabled(idx > 0, egui::Button::new("⤒").small())
                            .on_hover_text("Mover al principio de la cola")
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Top);
                        }
                    });
                });

                ui.add_space(6.0);

                // Progress bar
                let frac = item.progress_fraction();
                let pct_text = match item.total_bytes {
                    Some(total) if total > 0 => {
                        let base = format!(
                            "{:.1}%  ({} / {})",
                            frac * 100.0,
                            format_bytes(item.downloaded_bytes),
                            format_bytes(total)
                        );
                        if item.status.is_active() {
                            let eta = item
                                .eta_secs
                                .map(|s| format!(" · ETA {}", format_duration(s)))
                                .unwrap_or_default();
                            format!("{base}  ·  {}{eta}", format_speed(item.speed_bps))
                        } else {
                            base
                        }
                    }
                    _ => {
                        if item.status.is_active() {
                            format!(
                                "{}  ·  {}",
                                format_bytes(item.downloaded_bytes),
                                format_speed(item.speed_bps)
                            )
                        } else {
                            format_bytes(item.downloaded_bytes)
                        }
                    }
                };

                let bar_color = match item.status {
                    DownloadStatus::Completed => GREEN,
                    DownloadStatus::WaitingRetry { .. } => AMBER,
                    DownloadStatus::Paused => Color32::from_rgb(80, 90, 115),
                    _ => ACCENT,
                };

                ui.add(
                    ProgressBar::new(frac)
                        .desired_height(18.0)
                        .fill(bar_color)
                        .text(RichText::new(pct_text).small().color(Color32::WHITE)),
                );

                ui.add_space(6.0);

                // Path + error detail (if waiting retry)
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(item.dest_dir.to_string_lossy().as_ref())
                            .small()
                            .color(MUTED),
                    );
                    if let DownloadStatus::WaitingRetry { last_error, .. } = &item.status {
                        ui.label(RichText::new("·").small().color(MUTED));
                        ui.label(RichText::new(last_error).small().color(AMBER));
                    }
                });

                ui.add_space(6.0);

                // Action buttons row
                ui.horizontal(|ui| {
                    match item.status {
                        DownloadStatus::Downloading | DownloadStatus::Queued => {
                            if ui.button("Pausar").clicked() {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::WaitingRetry { .. } => {
                            if ui.button("Reintentar ahora").clicked() {
                                self.manager.resume_item(item.id);
                            }
                            if ui.button("Pausar").clicked() {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::Paused | DownloadStatus::Failed { .. } => {
                            if ui.button("Reanudar").clicked() {
                                self.manager.resume_item(item.id);
                            }
                        }
                        DownloadStatus::Completed => {}
                    }

                    let log_label = if item.show_logs {
                        format!("Ocultar logs ({})", item.logs.len())
                    } else {
                        format!("Logs ({})", item.logs.len())
                    };
                    if ui.button(log_label).clicked() {
                        self.manager.toggle_logs(item.id);
                    }

                    if ui.button("Abrir carpeta").clicked() {
                        open_folder_in_file_manager(&item.dest_dir);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.confirm_remove_id == Some(item.id) {
                            if ui.button("Cancelar").clicked() {
                                self.confirm_remove_id = None;
                            }
                            if ui
                                .button(RichText::new("Borrar archivo").color(RED))
                                .on_hover_text("Quitar de la lista y eliminar el archivo del disco")
                                .clicked()
                            {
                                self.manager.remove_item(item.id, true);
                                self.confirm_remove_id = None;
                            }
                            if ui
                                .button("Solo quitar")
                                .on_hover_text("Quitar de la lista conservando el archivo en disco")
                                .clicked()
                            {
                                self.manager.remove_item(item.id, false);
                                self.confirm_remove_id = None;
                            }
                        } else if ui.button(RichText::new("Quitar").color(RED)).clicked() {
                            self.confirm_remove_id = Some(item.id);
                        }
                    });
                });

                // Collapsible verbose wget log viewer
                if item.show_logs {
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(BG_LOG)
                        .corner_radius(CornerRadius::same(6))
                        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Salida verbose de wget")
                                        .small()
                                        .color(MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Copiar").clicked() {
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
                            ui.add_space(4.0);
                            ScrollArea::vertical()
                                .id_salt(("logs", item.id))
                                .max_height(150.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    if item.logs.is_empty() {
                                        ui.label(
                                            RichText::new("(sin salida todavía)")
                                                .font(FontId::monospace(11.0))
                                                .color(MUTED),
                                        );
                                    } else {
                                        for line in &item.logs {
                                            ui.label(
                                                RichText::new(line)
                                                    .font(FontId::monospace(11.0))
                                                    .color(Color32::from_rgb(200, 210, 224)),
                                            );
                                        }
                                    }
                                });
                        });
                }
            });
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = BG_PANEL;
    visuals.window_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(38, 43, 56);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(49, 56, 72);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.5);
    ctx.set_visuals(visuals);
}
