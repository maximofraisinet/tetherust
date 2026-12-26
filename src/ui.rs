use crate::dialogs::{open_folder_in_file_manager, pick_folder_blocking};
use crate::i18n::{self, Strings};
use crate::icon;
use crate::logger;
use crate::manager::{DownloadManager, MoveDir, ValidationState};
use crate::model::{
    DownloadItem, DownloadStatus, ExecutionMode, Language, ThemeMode, ValidationResult,
    format_bytes, format_duration, format_speed, format_speed_limit_mbps,
    normalize_speed_limit_mbps, now_epoch_ms,
};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Layout, Margin, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shadow, Stroke,
    StrokeKind, TextEdit, TextStyle, TextureHandle, Vec2,
};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

// ─── Amrit Palace Dual Palette (Light Parchment / Dark Midnight Roast) ───────
#[derive(Debug, Clone, Copy)]
struct Palette {
    is_dark: bool,

    // Top header band
    header_bg: Color32,
    header_rule: Color32,
    header_fg: Color32,
    header_muted: Color32,
    header_subtle: Color32,
    header_input_bg: Color32,
    header_input_hover: Color32,

    // Main canvas & surfaces
    canvas_bg: Color32,
    card_bg: Color32,
    surface_alt: Color32,
    input_bg: Color32,
    hairline: Color32,

    // Text hierarchy
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,

    // Sole chromatic accent & semantic
    accent: Color32,
    accent_text: Color32,
    danger: Color32,
    danger_hover_bg: Color32,

    // Button interaction states on canvas
    primary_hover_bg: Color32,
    primary_hover_fg: Color32,
    primary_press_bg: Color32,
    bar_completed: Color32,

    // Verbose log drawer
    log_bg: Color32,
    log_fg: Color32,
    log_muted: Color32,
}

impl Palette {
    fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Light => Self {
                is_dark: false,
                header_bg: Color32::from_rgb(41, 38, 34),          // Midnight Roast #292622
                header_rule: Color32::from_rgb(68, 63, 57),        // Subtle dark rule
                header_fg: Color32::from_rgb(216, 203, 184),       // Parchment #d8cbb8
                header_muted: Color32::from_rgb(151, 142, 129),    // Walnut #978e81
                header_subtle: Color32::from_rgb(182, 171, 156),   // Warm Stone #b6ab9c
                header_input_bg: Color32::from_rgb(54, 50, 45),
                header_input_hover: Color32::from_rgb(66, 61, 55),

                canvas_bg: Color32::from_rgb(216, 203, 184),       // Parchment #d8cbb8
                card_bg: Color32::from_rgb(216, 203, 184),         // Parchment #d8cbb8
                surface_alt: Color32::from_rgb(191, 180, 163),     // Linen #bfb4a3
                input_bg: Color32::from_rgb(225, 214, 197),        // Soft light parchment
                hairline: Color32::from_rgb(182, 171, 156),        // Warm Stone #b6ab9c

                text_primary: Color32::from_rgb(44, 44, 44),       // Onyx Warm #2c2c2c
                text_secondary: Color32::from_rgb(97, 91, 83),     // Espresso #615b53
                text_muted: Color32::from_rgb(151, 142, 129),      // Walnut #978e81

                accent: Color32::from_rgb(212, 150, 83),           // Saffron Glow #d49653
                accent_text: Color32::from_rgb(148, 92, 34),       // High-contrast spiced saffron
                danger: Color32::from_rgb(146, 56, 40),            // Warm rust
                danger_hover_bg: Color32::from_rgb(208, 189, 170),

                primary_hover_bg: Color32::from_rgb(44, 44, 44),   // Onyx Warm
                primary_hover_fg: Color32::from_rgb(216, 203, 184),// Parchment
                primary_press_bg: Color32::from_rgb(41, 38, 34),   // Midnight Roast
                bar_completed: Color32::from_rgb(44, 44, 44),      // Onyx Warm

                log_bg: Color32::from_rgb(41, 38, 34),             // Midnight Roast
                log_fg: Color32::from_rgb(216, 203, 184),          // Parchment
                log_muted: Color32::from_rgb(151, 142, 129),       // Walnut
            },
            ThemeMode::Dark => Self {
                is_dark: true,
                header_bg: Color32::from_rgb(31, 28, 25),          // Deepest Candlelit Roast
                header_rule: Color32::from_rgb(58, 53, 47),        // Warm dark hairline
                header_fg: Color32::from_rgb(216, 203, 184),       // Parchment #d8cbb8
                header_muted: Color32::from_rgb(151, 142, 129),    // Walnut #978e81
                header_subtle: Color32::from_rgb(182, 171, 156),   // Warm Stone #b6ab9c
                header_input_bg: Color32::from_rgb(44, 40, 36),
                header_input_hover: Color32::from_rgb(56, 51, 46),

                canvas_bg: Color32::from_rgb(41, 38, 34),          // Midnight Roast #292622
                card_bg: Color32::from_rgb(45, 42, 38),            // Onyx Warm #2d2a26
                surface_alt: Color32::from_rgb(54, 50, 45),        // Warm Charcoal surface
                input_bg: Color32::from_rgb(33, 30, 27),           // Deep matte roast
                hairline: Color32::from_rgb(74, 68, 60),           // Warm Umber 1px rule

                text_primary: Color32::from_rgb(216, 203, 184),    // Parchment #d8cbb8
                text_secondary: Color32::from_rgb(182, 171, 156),  // Warm Stone #b6ab9c
                text_muted: Color32::from_rgb(138, 129, 117),      // Muted Walnut

                accent: Color32::from_rgb(212, 150, 83),           // Saffron Glow #d49653
                accent_text: Color32::from_rgb(212, 150, 83),      // Saffron Glow (6.4:1 on dark)
                danger: Color32::from_rgb(214, 122, 102),          // Soft muted terracotta
                danger_hover_bg: Color32::from_rgb(64, 45, 40),

                primary_hover_bg: Color32::from_rgb(216, 203, 184),// Parchment invert
                primary_hover_fg: Color32::from_rgb(41, 38, 34),   // Midnight Roast
                primary_press_bg: Color32::from_rgb(191, 180, 163),// Linen
                bar_completed: Color32::from_rgb(216, 203, 184),   // Parchment

                log_bg: Color32::from_rgb(27, 25, 22),             // Obsidian Roast
                log_fg: Color32::from_rgb(216, 203, 184),          // Parchment
                log_muted: Color32::from_rgb(138, 129, 117),       // Muted Walnut
            },
        }
    }
}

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
    PrimaryCanvas,
    SecondaryCanvas,
    DangerCanvas,
    OnDark,
}

struct PendingConfirm {
    info: ValidationResult,
    filename: String,
    dest_dir: String,
    insert_at_top: bool,
    max_speed_mbps: f64,
}

pub struct TetherustApp {
    manager: DownloadManager,
    url_input: String,
    pending_confirm: Option<PendingConfirm>,
    confirm_remove_id: Option<u64>,
    folder_rx: Option<(FolderPickerTarget, Receiver<Option<PathBuf>>)>,
    applied_theme: ThemeMode,
    logo_texture: Option<TextureHandle>,
    speed_drafts: HashMap<u64, f64>,
}

impl TetherustApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_fonts(&cc.egui_ctx);
        let manager = DownloadManager::new();
        let initial_theme = manager.state.lock().unwrap().settings.theme;
        apply_theme(&cc.egui_ctx, &Palette::for_mode(initial_theme));
        let logo_texture = icon::load_logo_texture(&cc.egui_ctx);
        Self {
            manager,
            url_input: String::new(),
            pending_confirm: None,
            confirm_remove_id: None,
            folder_rx: None,
            applied_theme: initial_theme,
            logo_texture,
            speed_drafts: HashMap::new(),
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

    fn open_folder_picker(&mut self, target: FolderPickerTarget, initial: PathBuf, title: String) {
        if self.folder_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let res = pick_folder_blocking(&initial, &title);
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
                    max_speed_mbps: 0.0,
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

        let pal = Palette::for_mode(settings.theme);
        if self.applied_theme != settings.theme {
            apply_theme(ctx, &pal);
            self.applied_theme = settings.theme;
        }

        let lang = settings.language;
        let t = i18n::tr(lang);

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

        // ─── Dark Editorial Header Bar ───────────────────────────────────────
        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::new()
                    .fill(pal.header_bg)
                    .inner_margin(Margin::symmetric(28, 15)),
            )
            .show(ctx, |ui| {
                // Bottom 1px editorial hairline when in dark mode for crisp band separation
                if pal.is_dark {
                    let screen = ctx.screen_rect();
                    let bottom_y = ui.max_rect().bottom() + 15.0;
                    ui.painter().line_segment(
                        [
                            Pos2::new(screen.left(), bottom_y),
                            Pos2::new(screen.right(), bottom_y),
                        ],
                        Stroke::new(1.0, pal.header_rule),
                    );
                }

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    // Original SVG brand emblem + whisper-weight serif wordmark
                    if let Some(logo) = &self.logo_texture {
                        ui.add(egui::Image::new((logo.id(), Vec2::splat(30.0))));
                    }
                    ui.label(
                        RichText::new("TETHERUST")
                            .font(font_serif(29.0))
                            .color(pal.header_fg),
                    );

                    // Subtle saffron decorative dot + version caption
                    draw_accent_dot(ui, pal.accent, 2.8);
                    ui.label(
                        RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                            .font(font_sans(12.5))
                            .color(pal.header_muted),
                    );

                    ui.add_space(4.0);
                    vertical_rule(ui, 22.0, pal.header_rule);
                    ui.add_space(4.0);

                    // Execution mode text-link tabs
                    let mut mode = settings.mode;
                    if nav_tab_button(ui, t.mode_serial, mode == ExecutionMode::Serial, &pal)
                        .clicked()
                    {
                        mode = ExecutionMode::Serial;
                    }
                    if nav_tab_button(ui, t.mode_parallel, mode == ExecutionMode::Parallel, &pal)
                        .clicked()
                    {
                        mode = ExecutionMode::Parallel;
                    }
                    if mode != settings.mode {
                        self.manager.update_settings(|s| s.mode = mode);
                    }

                    if settings.mode == ExecutionMode::Parallel {
                        let mut max_p = settings.max_parallel;
                        ui.label(
                            RichText::new(t.max_label)
                                .font(font_sans(12.5))
                                .color(pal.header_muted),
                        );
                        if dark_drag_value(ui, &mut max_p, 1..=8, 0.1, "", &pal).changed() {
                            self.manager.update_settings(|s| s.max_parallel = max_p);
                        }
                    }

                    ui.add_space(4.0);
                    vertical_rule(ui, 22.0, pal.header_rule);
                    ui.add_space(4.0);

                    // Retry delay
                    let mut retry_s = settings.retry_delay_secs;
                    ui.label(
                        RichText::new(t.retry_label)
                            .font(font_sans(12.5))
                            .color(pal.header_muted),
                    );
                    if dark_drag_value_u64(ui, &mut retry_s, 3..=300, "s", &pal).changed() {
                        self.manager
                            .update_settings(|s| s.retry_delay_secs = retry_s);
                    }

                    ui.add_space(4.0);
                    vertical_rule(ui, 22.0, pal.header_rule);
                    ui.add_space(4.0);

                    // Auto-resume checkbox
                    let mut auto_resume = settings.auto_resume_on_start;
                    if custom_checkbox(ui, &mut auto_resume, t.auto_resume, true, &pal)
                        .on_hover_text(t.auto_resume_tooltip)
                        .changed()
                    {
                        self.manager
                            .update_settings(|s| s.auto_resume_on_start = auto_resume);
                    }

                    // Right side: theme toggle, language toggle, folder selector
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        // Theme toggle (Sun / Moon thin 1px vector icon)
                        let theme_tooltip = if settings.theme == ThemeMode::Dark {
                            t.theme_to_light_tooltip
                        } else {
                            t.theme_to_dark_tooltip
                        };
                        if theme_toggle_button(ui, settings.theme, &pal)
                            .on_hover_text(theme_tooltip)
                            .clicked()
                        {
                            self.manager.update_settings(|s| s.theme = s.theme.toggled());
                        }

                        // Language toggle (EN / ES)
                        if ghost_button(
                            ui,
                            lang.code(),
                            GhostStyle::OnDark,
                            true,
                            Vec2::new(40.0, 30.0),
                            &pal,
                        )
                        .on_hover_text(t.lang_toggle_tooltip)
                        .clicked()
                        {
                            self.manager
                                .update_settings(|s| s.language = s.language.toggled());
                        }

                        ui.add_space(2.0);
                        vertical_rule(ui, 20.0, pal.header_rule);
                        ui.add_space(2.0);

                        if ghost_button(
                            ui,
                            t.folder_btn,
                            GhostStyle::OnDark,
                            true,
                            Vec2::new(86.0, 30.0),
                            &pal,
                        )
                        .on_hover_text(format!(
                            "{}\n{}",
                            t.default_folder_tooltip_prefix,
                            settings.default_dir.display()
                        ))
                        .clicked()
                        {
                            self.open_folder_picker(
                                FolderPickerTarget::DefaultDir,
                                settings.default_dir.clone(),
                                t.pick_folder_title.to_string(),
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
                                    .color(pal.header_subtle),
                            )
                            .truncate(),
                        );
                    });
                });
            });

        // ─── Editorial Footer Status Bar ─────────────────────────────────────
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::new()
                    .fill(pal.surface_alt)
                    .inner_margin(Margin::symmetric(28, 11)),
            )
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                let top_y = ui.max_rect().top() - 11.0;
                ui.painter().line_segment(
                    [
                        Pos2::new(screen.left(), top_y),
                        Pos2::new(screen.right(), top_y),
                    ],
                    Stroke::new(1.0, pal.hairline),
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
                            "{}: {}   ·   {}: {}   ·   {}: {}   ·   {}: {}",
                            t.stat_active,
                            active_count,
                            t.stat_queued,
                            queued_count,
                            t.stat_waiting,
                            retry_count,
                            t.stat_completed,
                            completed_count
                        ))
                        .font(font_sans(13.0))
                        .color(pal.text_secondary),
                    );

                    if total_speed > 1.0 {
                        vertical_rule(ui, 14.0, pal.hairline);
                        draw_accent_dot(ui, pal.accent, 3.5);
                        ui.label(
                            RichText::new(format_speed(total_speed))
                                .font(font_bold(13.5))
                                .color(pal.text_primary),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if footer_link_button(ui, t.app_logs_btn, &pal)
                            .on_hover_text(format!(
                                "{}\n{}",
                                t.app_logs_tooltip_prefix,
                                logger::log_file_path().display()
                            ))
                            .clicked()
                        {
                            let dir = logger::ensure_log_dir();
                            open_folder_in_file_manager(&dir);
                        }
                        vertical_rule(ui, 13.0, pal.hairline);
                        if let Ok(ver) = &wget_version {
                            ui.label(
                                RichText::new(ver)
                                    .font(font_sans(13.0))
                                    .color(pal.text_secondary),
                            );
                        }
                        if let Some(notice) = &last_notice {
                            ui.label(
                                RichText::new(notice)
                                    .font(font_sans(13.0))
                                    .color(pal.accent_text),
                            );
                        }
                    });
                });
            });

        // ─── Main Editorial Canvas ───────────────────────────────────────────
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.canvas_bg)
                    .inner_margin(Margin::symmetric(32, 26)),
            )
            .show(ctx, |ui| {
                if let Err(err) = &wget_version {
                    Frame::new()
                        .fill(pal.surface_alt)
                        .corner_radius(CornerRadius::ZERO)
                        .stroke(Stroke::new(1.0, pal.danger))
                        .inner_margin(Margin::symmetric(18, 14))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} {err}. {}",
                                    t.wget_missing_prefix, t.wget_missing_hint
                                ))
                                .font(font_sans(14.0))
                                .color(pal.danger),
                            );
                        });
                    ui.add_space(18.0);
                }

                // ─── URL Input Section ───────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(t.new_download_label)
                            .font(font_sans(13.0))
                            .color(pal.text_secondary),
                    );
                    draw_accent_dot(ui, pal.accent, 2.5);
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
                        t.url_placeholder,
                        Vec2::new(input_w, 44.0),
                        !is_checking,
                        &pal,
                    );

                    let submit_enter = edit_resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));

                    let can_download = !is_checking
                        && !self.url_input.trim().is_empty()
                        && wget_version.is_ok();

                    let btn_label = if is_checking {
                        t.checking_btn
                    } else {
                        t.download_btn
                    };

                    let btn_resp = ghost_button(
                        ui,
                        btn_label,
                        GhostStyle::PrimaryCanvas,
                        can_download,
                        Vec2::new(btn_w, 44.0),
                        &pal,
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
                        ui.add(egui::Spinner::new().size(16.0).color(pal.accent));
                        ui.label(
                            RichText::new(format!("{} {url}...", t.checking_status_prefix))
                                .font(font_sans(14.0))
                                .color(pal.text_secondary),
                        );
                    });
                }

                ui.add_space(22.0);
                hairline_rule(ui, pal.hairline);
                ui.add_space(22.0);

                // ─── Queue Section Header & Bulk Controls ────────────────────
                if !items.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t.queue_heading)
                                .font(font_serif(30.0))
                                .color(pal.text_primary),
                        );
                        ui.add_space(6.0);
                        Frame::new()
                            .fill(pal.surface_alt)
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(8, 3))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}", items.len()))
                                        .font(font_bold(13.0))
                                        .color(pal.text_primary),
                                );
                            });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let has_completed = items.iter().any(|i| i.status.is_finished());

                            if ghost_button(
                                ui,
                                t.clear_completed,
                                GhostStyle::SecondaryCanvas,
                                has_completed,
                                Vec2::new(0.0, 34.0),
                                &pal,
                            )
                            .clicked()
                            {
                                self.manager.clear_completed();
                            }
                            if ghost_button(
                                ui,
                                t.pause_all,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                &pal,
                            )
                            .clicked()
                            {
                                self.manager.pause_all();
                            }
                            if ghost_button(
                                ui,
                                t.resume_all,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                &pal,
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
                    ui.add_space(36.0);
                    ui.vertical(|ui| {
                        if let Some(logo) = &self.logo_texture {
                            ui.add(egui::Image::new((logo.id(), Vec2::splat(56.0))));
                            ui.add_space(18.0);
                        }
                        ui.label(
                            RichText::new(t.queue_heading)
                                .font(font_sans(13.0))
                                .color(pal.text_secondary),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(t.empty_heading)
                                .font(font_serif(44.0))
                                .color(pal.text_primary),
                        );
                        ui.add_space(14.0);

                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(52.0, 2.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::ZERO, pal.accent);

                        ui.add_space(16.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(t.empty_body)
                                    .font(font_sans(15.0))
                                    .color(pal.text_secondary),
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
                                self.render_download_card(ui, idx, total_items, item, lang, t, &pal);
                                ui.add_space(14.0);
                            }
                        });
                }
            });

        // Confirmation modal when URL validation succeeded
        self.render_confirmation_modal(ctx, t, &pal);

        // Validation error modal
        if let ValidationState::Error { url, message } = validation {
            dim_modal_backdrop(ctx, "error_backdrop", &pal);
            egui::Window::new("error_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(580.0)
                .frame(modal_frame(&pal))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(t.error_title)
                            .font(font_serif(28.0))
                            .color(pal.text_primary),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t.error_subtitle)
                            .font(font_sans(14.5))
                            .color(pal.danger),
                    );
                    ui.add_space(12.0);
                    hairline_rule(ui, pal.hairline);
                    ui.add_space(12.0);

                    Frame::new()
                        .fill(pal.log_bg)
                        .corner_radius(CornerRadius::ZERO)
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                ui.label(
                                    RichText::new(&message)
                                        .font(font_mono(13.0))
                                        .color(pal.log_fg),
                                );
                            });
                        });

                    ui.add_space(18.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if ghost_button(
                            ui,
                            t.retry_btn,
                            GhostStyle::PrimaryCanvas,
                            true,
                            Vec2::new(124.0, 38.0),
                            &pal,
                        )
                        .clicked()
                        {
                            self.manager.start_validation(url);
                        }
                        if ghost_button(
                            ui,
                            t.close_btn,
                            GhostStyle::SecondaryCanvas,
                            true,
                            Vec2::new(100.0, 38.0),
                            &pal,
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
    fn render_confirmation_modal(&mut self, ctx: &egui::Context, t: &Strings, pal: &Palette) {
        let mut action: Option<bool> = None; // Some(true)=confirm, Some(false)=cancel
        let mut pick_dir: Option<PathBuf> = None;

        if let Some(confirm) = &mut self.pending_confirm {
            dim_modal_backdrop(ctx, "confirm_backdrop", pal);
            egui::Window::new("confirm_window")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .default_width(630.0)
                .min_width(630.0)
                .frame(modal_frame(pal))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(t.confirm_title)
                            .font(font_serif(30.0))
                            .color(pal.text_primary),
                    );

                    ui.add_space(12.0);
                    hairline_rule(ui, pal.hairline);
                    ui.add_space(14.0);

                    // Summary stats strip (sharp 0px corners)
                    Frame::new()
                        .fill(pal.surface_alt)
                        .corner_radius(CornerRadius::ZERO)
                        .stroke(Stroke::new(1.0, pal.hairline))
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t.total_size_label)
                                        .font(font_sans(13.0))
                                        .color(pal.text_secondary),
                                );
                                ui.add_space(6.0);
                                let size_str = confirm
                                    .info
                                    .total_bytes
                                    .map(format_bytes)
                                    .unwrap_or_else(|| t.unknown_size.to_string());
                                ui.label(
                                    RichText::new(size_str)
                                        .font(font_bold(17.0))
                                        .color(pal.text_primary),
                                );

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if confirm.info.supports_resume {
                                        ui.label(
                                            RichText::new(t.supports_resume)
                                                .font(font_bold(13.0))
                                                .color(pal.text_primary),
                                        );
                                        draw_accent_dot(ui, pal.accent, 3.5);
                                    } else {
                                        ui.label(
                                            RichText::new(t.resume_not_announced)
                                                .font(font_sans(13.0))
                                                .color(pal.accent_text),
                                        );
                                    }
                                });
                            });

                            if let Some(ct) = &confirm.info.content_type {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}   ·   HTTP {}",
                                        t.type_label,
                                        ct,
                                        confirm
                                            .info
                                            .http_status
                                            .map(|s| s.to_string())
                                            .unwrap_or_else(|| "?".to_string())
                                    ))
                                    .font(font_sans(13.0))
                                    .color(pal.text_secondary),
                                );
                            }
                        });

                    ui.add_space(16.0);

                    egui::Grid::new("confirm_grid")
                        .num_columns(2)
                        .spacing([14.0, 12.0])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(t.file_label)
                                    .font(font_sans(13.0))
                                    .color(pal.text_secondary),
                            );
                            styled_text_input(
                                ui,
                                &mut confirm.filename,
                                t.file_placeholder,
                                Vec2::new(455.0, 36.0),
                                true,
                                pal,
                            );
                            ui.end_row();

                            ui.label(
                                RichText::new(t.destination_label)
                                    .font(font_sans(13.0))
                                    .color(pal.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                styled_text_input(
                                    ui,
                                    &mut confirm.dest_dir,
                                    t.destination_placeholder,
                                    Vec2::new(347.0, 36.0),
                                    true,
                                    pal,
                                );
                                if ghost_button(
                                    ui,
                                    t.choose_btn,
                                    GhostStyle::SecondaryCanvas,
                                    true,
                                    Vec2::new(98.0, 36.0),
                                    pal,
                                )
                                .clicked()
                                {
                                    pick_dir = Some(PathBuf::from(&confirm.dest_dir));
                                }
                            });
                            ui.end_row();

                            ui.label(
                                RichText::new(t.speed_limit_label)
                                    .font(font_sans(13.0))
                                    .color(pal.text_secondary),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                canvas_speed_drag_value(
                                    ui,
                                    &mut confirm.max_speed_mbps,
                                    t.speed_unlimited,
                                    Vec2::new(136.0, 36.0),
                                    pal,
                                )
                                .on_hover_text(t.speed_limit_tooltip);
                                if confirm.max_speed_mbps >= 0.05
                                    && clear_limit_icon_button(ui, 36.0, pal)
                                        .on_hover_text(t.clear_limit_tooltip)
                                        .clicked()
                                {
                                    confirm.max_speed_mbps = 0.0;
                                }
                                ui.label(
                                    RichText::new(t.speed_limit_hint)
                                        .font(font_sans(13.0))
                                        .color(pal.text_muted),
                                );
                            });
                            ui.end_row();
                        });

                    ui.add_space(14.0);
                    custom_checkbox(ui, &mut confirm.insert_at_top, t.insert_top_label, false, pal);

                    ui.add_space(10.0);
                    egui::CollapsingHeader::new(
                        RichText::new(t.http_headers_label)
                            .font(font_sans(13.0))
                            .color(pal.text_secondary),
                    )
                    .default_open(false)
                    .show(ui, |ui| {
                        Frame::new()
                            .fill(pal.log_bg)
                            .corner_radius(CornerRadius::ZERO)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ScrollArea::vertical().max_height(130.0).show(ui, |ui| {
                                    let text = confirm.info.raw_log.join("\n");
                                    ui.label(
                                        RichText::new(text)
                                            .font(font_mono(12.5))
                                            .color(pal.log_fg),
                                    );
                                });
                            });
                    });

                    ui.add_space(16.0);
                    hairline_rule(ui, pal.hairline);
                    ui.add_space(14.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let can_start = !confirm.filename.trim().is_empty()
                            && !confirm.dest_dir.trim().is_empty();

                        if ghost_button(
                            ui,
                            t.confirm_and_download_btn,
                            GhostStyle::PrimaryCanvas,
                            can_start,
                            Vec2::new(210.0, 40.0),
                            pal,
                        )
                        .clicked()
                        {
                            action = Some(true);
                        }
                        if ghost_button(
                            ui,
                            t.cancel_btn,
                            GhostStyle::SecondaryCanvas,
                            true,
                            Vec2::new(110.0, 40.0),
                            pal,
                        )
                        .clicked()
                        {
                            action = Some(false);
                        }
                    });
                });
        }

        if let Some(dir) = pick_dir {
            self.open_folder_picker(
                FolderPickerTarget::ConfirmModal,
                dir,
                t.pick_folder_title.to_string(),
            );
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
                        normalize_speed_limit_mbps(confirm.max_speed_mbps),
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

    #[allow(clippy::too_many_arguments)]
    fn render_download_card(
        &mut self,
        ui: &mut egui::Ui,
        idx: usize,
        total_items: usize,
        item: &DownloadItem,
        lang: Language,
        t: &Strings,
        pal: &Palette,
    ) {
        let now = now_epoch_ms();
        let (status_label, status_text_color, dot_color) = match &item.status {
            DownloadStatus::Queued => {
                (t.status_queued.to_string(), pal.text_secondary, Some(pal.text_muted))
            }
            DownloadStatus::Downloading => {
                (t.status_downloading.to_string(), pal.accent_text, Some(pal.accent))
            }
            DownloadStatus::WaitingRetry {
                attempt,
                next_retry_epoch_ms,
                ..
            } => {
                let rem_secs = next_retry_epoch_ms.saturating_sub(now).div_ceil(1000);
                (
                    i18n::format_waiting_retry(lang, *attempt, rem_secs),
                    pal.accent_text,
                    Some(pal.accent),
                )
            }
            DownloadStatus::Paused => (t.status_paused.to_string(), pal.text_secondary, None),
            DownloadStatus::Completed => (
                t.status_completed.to_string(),
                pal.text_primary,
                Some(pal.text_primary),
            ),
            DownloadStatus::Failed { .. } => {
                (t.status_failed.to_string(), pal.danger, Some(pal.danger))
            }
        };

        let is_active = item.status.is_active();
        let border_color = if is_active {
            if pal.is_dark {
                pal.accent.gamma_multiply(0.65)
            } else {
                pal.text_primary
            }
        } else {
            pal.hairline
        };

        let card_resp = Frame::new()
            .fill(pal.card_bg)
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
                            .color(pal.text_muted),
                    );
                    ui.label(
                        RichText::new(&item.filename)
                            .font(font_bold(16.5))
                            .color(pal.text_primary),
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

                        if icon_reorder_button(ui, ReorderIcon::Down, idx + 1 < total_items, pal)
                            .on_hover_text(t.move_down_tooltip)
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Down);
                        }
                        if icon_reorder_button(ui, ReorderIcon::Up, idx > 0, pal)
                            .on_hover_text(t.move_up_tooltip)
                            .clicked()
                        {
                            self.manager.move_item(item.id, MoveDir::Up);
                        }
                        if icon_reorder_button(ui, ReorderIcon::Top, idx > 0, pal)
                            .on_hover_text(t.move_top_tooltip)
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

                    if let Some(total) = item.total_bytes.filter(|&tot| tot > 0) {
                        ui.label(
                            RichText::new(format!("{:.1}%", frac * 100.0))
                                .font(font_bold(15.0))
                                .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} / {}",
                                format_bytes(item.downloaded_bytes),
                                format_bytes(total)
                            ))
                            .font(font_sans(14.0))
                            .color(pal.text_secondary),
                        );
                    } else {
                        ui.label(
                            RichText::new(format_bytes(item.downloaded_bytes))
                                .font(font_bold(15.0))
                                .color(pal.text_primary),
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if is_active {
                            if let Some(eta) = item.eta_secs {
                                ui.label(
                                    RichText::new(format!("ETA {}", format_duration(eta)))
                                        .font(font_sans(14.0))
                                        .color(pal.text_secondary),
                                );
                                ui.label(
                                    RichText::new("·")
                                        .font(font_sans(14.0))
                                        .color(pal.text_muted),
                                );
                            }
                            if let Some(limit) = item.max_speed_mbps {
                                Frame::new()
                                    .fill(pal.surface_alt)
                                    .corner_radius(CornerRadius::same(3))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                t.max_cap_prefix,
                                                format_speed_limit_mbps(limit)
                                            ))
                                            .font(font_sans(12.5))
                                            .color(pal.text_secondary),
                                        );
                                    });
                            }
                            ui.label(
                                RichText::new(format_speed(item.speed_bps))
                                    .font(font_bold(14.0))
                                    .color(pal.accent_text),
                            );
                        } else if !item.status.is_finished() {
                            if let Some(limit) = item.max_speed_mbps {
                                Frame::new()
                                    .fill(pal.surface_alt)
                                    .corner_radius(CornerRadius::same(3))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {}",
                                                t.max_cap_prefix,
                                                format_speed_limit_mbps(limit)
                                            ))
                                            .font(font_sans(12.5))
                                            .color(pal.text_secondary),
                                        );
                                    });
                            }
                        }
                    });
                });

                ui.add_space(8.0);

                let bar_color = match item.status {
                    DownloadStatus::Downloading => pal.accent,
                    DownloadStatus::Completed => pal.bar_completed,
                    DownloadStatus::WaitingRetry { .. } => pal.accent.gamma_multiply(0.75),
                    DownloadStatus::Failed { .. } => pal.danger,
                    DownloadStatus::Paused | DownloadStatus::Queued => pal.text_muted,
                };
                editorial_progress_bar(ui, frac, bar_color, pal.surface_alt);

                ui.add_space(12.0);

                // ─── Row 3: Destination Path + Retry/Error Detail ────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(item.dest_dir.to_string_lossy().as_ref())
                            .font(font_sans(13.5))
                            .color(pal.text_secondary),
                    );
                    if let DownloadStatus::WaitingRetry { last_error, .. } = &item.status {
                        ui.label(
                            RichText::new("·")
                                .font(font_sans(13.5))
                                .color(pal.text_muted),
                        );
                        ui.label(
                            RichText::new(last_error)
                                .font(font_sans(13.5))
                                .color(pal.accent_text),
                        );
                    }
                    if let DownloadStatus::Failed { reason } = &item.status {
                        ui.label(
                            RichText::new("·")
                                .font(font_sans(13.5))
                                .color(pal.text_muted),
                        );
                        ui.label(
                            RichText::new(reason)
                                .font(font_sans(13.5))
                                .color(pal.danger),
                        );
                    }
                });

                ui.add_space(14.0);
                hairline_rule(ui, pal.hairline.gamma_multiply(0.75));
                ui.add_space(12.0);

                // ─── Row 4: Ghost Outlined Action Buttons ────────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;

                    match item.status {
                        DownloadStatus::Downloading | DownloadStatus::Queued => {
                            if ghost_button(
                                ui,
                                t.pause_btn,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .clicked()
                            {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::WaitingRetry { .. } => {
                            if ghost_button(
                                ui,
                                t.retry_now_btn,
                                GhostStyle::PrimaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .clicked()
                            {
                                self.manager.resume_item(item.id);
                            }
                            if ghost_button(
                                ui,
                                t.pause_btn,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .clicked()
                            {
                                self.manager.pause_item(item.id);
                            }
                        }
                        DownloadStatus::Paused | DownloadStatus::Failed { .. } => {
                            if ghost_button(
                                ui,
                                t.resume_btn,
                                GhostStyle::PrimaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .clicked()
                            {
                                self.manager.resume_item(item.id);
                            }
                        }
                        DownloadStatus::Completed => {}
                    }

                    let log_label = if item.show_logs {
                        format!("{} ({})", t.hide_logs_word, item.logs.len())
                    } else {
                        format!("{} ({})", t.logs_word, item.logs.len())
                    };
                    if ghost_button(
                        ui,
                        &log_label,
                        GhostStyle::SecondaryCanvas,
                        true,
                        Vec2::new(0.0, 34.0),
                        pal,
                    )
                    .clicked()
                    {
                        self.manager.toggle_logs(item.id);
                    }

                    if ghost_button(
                        ui,
                        t.open_folder_btn,
                        GhostStyle::SecondaryCanvas,
                        true,
                        Vec2::new(0.0, 34.0),
                        pal,
                    )
                    .clicked()
                    {
                        open_folder_in_file_manager(&item.dest_dir);
                    }

                    // Per-download max speed limit (MB/s)
                    if !item.status.is_finished() {
                        ui.add_space(2.0);
                        vertical_rule(ui, 20.0, pal.hairline);
                        ui.add_space(2.0);

                        ui.label(
                            RichText::new(t.speed_limit_short)
                                .font(font_sans(12.5))
                                .color(pal.text_secondary),
                        );

                        let mut draft = self
                            .speed_drafts
                            .get(&item.id)
                            .copied()
                            .unwrap_or_else(|| item.max_speed_mbps.unwrap_or(0.0));

                        let drag_resp = canvas_speed_drag_value(
                            ui,
                            &mut draft,
                            t.speed_unlimited,
                            Vec2::new(118.0, 34.0),
                            pal,
                        )
                        .on_hover_text(t.speed_limit_tooltip);

                        if drag_resp.changed() || drag_resp.dragged() || drag_resp.has_focus() {
                            self.speed_drafts.insert(item.id, draft);
                        }

                        if drag_resp.drag_stopped() || drag_resp.lost_focus() {
                            let committed = self.speed_drafts.remove(&item.id).unwrap_or(draft);
                            self.manager
                                .set_item_speed_limit(item.id, normalize_speed_limit_mbps(committed));
                        }

                        if draft >= 0.05
                            && clear_limit_icon_button(ui, 34.0, pal)
                                .on_hover_text(t.clear_limit_tooltip)
                                .clicked()
                        {
                            self.speed_drafts.remove(&item.id);
                            self.manager.set_item_speed_limit(item.id, None);
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if self.confirm_remove_id == Some(item.id) {
                            if ghost_button(
                                ui,
                                t.cancel_btn,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .clicked()
                            {
                                self.confirm_remove_id = None;
                            }
                            if ghost_button(
                                ui,
                                t.delete_file_btn,
                                GhostStyle::DangerCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .on_hover_text(t.delete_file_tooltip)
                            .clicked()
                            {
                                self.manager.remove_item(item.id, true);
                                self.confirm_remove_id = None;
                            }
                            if ghost_button(
                                ui,
                                t.remove_only_btn,
                                GhostStyle::SecondaryCanvas,
                                true,
                                Vec2::new(0.0, 34.0),
                                pal,
                            )
                            .on_hover_text(t.remove_only_tooltip)
                            .clicked()
                            {
                                self.manager.remove_item(item.id, false);
                                self.confirm_remove_id = None;
                            }
                        } else if ghost_button(
                            ui,
                            t.remove_btn,
                            GhostStyle::DangerCanvas,
                            true,
                            Vec2::new(0.0, 34.0),
                            pal,
                        )
                        .clicked()
                        {
                            self.confirm_remove_id = Some(item.id);
                        }
                    });
                });

                // ─── Collapsible Verbose Wget Log Drawer ─────────────────────
                if item.show_logs {
                    ui.add_space(14.0);
                    Frame::new()
                        .fill(pal.log_bg)
                        .corner_radius(CornerRadius::ZERO)
                        .stroke(if pal.is_dark {
                            Stroke::new(1.0, pal.hairline)
                        } else {
                            Stroke::NONE
                        })
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t.verbose_logs_title)
                                        .font(font_sans(12.5))
                                        .color(pal.log_muted),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ghost_button(
                                        ui,
                                        t.copy_btn,
                                        GhostStyle::OnDark,
                                        true,
                                        Vec2::new(72.0, 26.0),
                                        pal,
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
                                            RichText::new(t.no_logs_yet)
                                                .font(font_mono(13.0))
                                                .color(pal.log_muted),
                                        );
                                    } else {
                                        for line in &item.logs {
                                            ui.label(
                                                RichText::new(line)
                                                    .font(font_mono(13.0))
                                                    .color(pal.log_fg),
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
                .rect_filled(accent_bar, CornerRadius::ZERO, pal.accent);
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
    pal: &Palette,
) -> Response {
    let font_id = font_sans(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, Color32::WHITE);
    let pad = Vec2::new(14.0, 7.0);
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
            GhostStyle::PrimaryCanvas => {
                if !enabled {
                    (Color32::TRANSPARENT, pal.hairline, pal.text_muted)
                } else if pressed {
                    (pal.primary_press_bg, pal.primary_press_bg, pal.primary_hover_fg)
                } else if hovered {
                    (pal.primary_hover_bg, pal.primary_hover_bg, pal.primary_hover_fg)
                } else {
                    (Color32::TRANSPARENT, pal.text_primary, pal.text_primary)
                }
            }
            GhostStyle::SecondaryCanvas => {
                if !enabled {
                    (
                        Color32::TRANSPARENT,
                        pal.hairline.gamma_multiply(0.65),
                        pal.text_muted,
                    )
                } else if pressed {
                    (pal.primary_hover_bg, pal.primary_hover_bg, pal.primary_hover_fg)
                } else if hovered {
                    (pal.surface_alt, pal.text_primary, pal.text_primary)
                } else {
                    (Color32::TRANSPARENT, pal.hairline, pal.text_primary)
                }
            }
            GhostStyle::DangerCanvas => {
                if !enabled {
                    (Color32::TRANSPARENT, pal.hairline, pal.text_muted)
                } else if pressed {
                    (pal.danger, pal.danger, pal.header_fg)
                } else if hovered {
                    (pal.danger_hover_bg, pal.danger, pal.danger)
                } else {
                    (Color32::TRANSPARENT, pal.hairline, pal.danger)
                }
            }
            GhostStyle::OnDark => {
                if !enabled {
                    (Color32::TRANSPARENT, pal.header_rule, pal.header_muted)
                } else if pressed {
                    (pal.header_fg, pal.header_fg, pal.header_bg)
                } else if hovered {
                    (pal.header_input_hover, pal.header_fg, pal.header_fg)
                } else {
                    (Color32::TRANSPARENT, pal.header_subtle.gamma_multiply(0.65), pal.header_fg)
                }
            }
        };

        let stroke_w = if matches!(style, GhostStyle::PrimaryCanvas) && enabled {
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

fn theme_toggle_button(ui: &mut egui::Ui, mode: ThemeMode, pal: &Palette) -> Response {
    let size = Vec2::splat(30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();

        let (fill, border, fg) = if pressed {
            (pal.header_fg, pal.header_fg, pal.header_bg)
        } else if hovered {
            (pal.header_input_hover, pal.accent, pal.accent)
        } else {
            (
                Color32::TRANSPARENT,
                pal.header_subtle.gamma_multiply(0.65),
                pal.header_fg,
            )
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
        let stroke = Stroke::new(1.25, fg);

        match mode {
            // Currently Dark -> show crisp thin-stroke Sun icon (click to switch to Light)
            ThemeMode::Dark => {
                painter.circle_stroke(c, 3.6, stroke);
                for i in 0..8 {
                    let angle = (i as f32) * TAU / 8.0;
                    let (sin_a, cos_a) = angle.sin_cos();
                    let p1 = Pos2::new(c.x + cos_a * 5.6, c.y + sin_a * 5.6);
                    let p2 = Pos2::new(c.x + cos_a * 7.6, c.y + sin_a * 7.6);
                    painter.line_segment([p1, p2], stroke);
                }
            }
            // Currently Light -> show crisp thin-stroke Crescent Moon icon (click to switch to Dark)
            ThemeMode::Light => {
                // Draw crescent using two circles (outer stroke + masked inner offset)
                let bg = if fill == Color32::TRANSPARENT {
                    pal.header_bg
                } else {
                    fill
                };
                painter.circle_filled(c, 5.5, fg);
                painter.circle_filled(Pos2::new(c.x + 2.8, c.y - 2.0), 4.6, bg);
            }
        }
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn nav_tab_button(ui: &mut egui::Ui, label: &str, active: bool, pal: &Palette) -> Response {
    let font_id = font_sans(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), pal.header_fg);
    let desired = Vec2::new(galley.size().x + 8.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let text_color = if active || hovered {
            pal.header_fg
        } else {
            pal.header_muted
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
                Stroke::new(1.5, pal.accent),
            );
        } else if hovered {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 4.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 4.0, rect.bottom() - 2.0),
                ],
                Stroke::new(1.0, pal.header_subtle.gamma_multiply(0.5)),
            );
        }
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn custom_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    on_dark_header: bool,
    pal: &Palette,
) -> Response {
    let font_id = font_sans(if on_dark_header { 13.0 } else { 14.5 });
    let text_color = if on_dark_header {
        pal.header_fg
    } else {
        pal.text_primary
    };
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

        let (border, fill, check_color) = if on_dark_header {
            (
                if *checked {
                    pal.accent
                } else if hovered {
                    pal.header_fg
                } else {
                    pal.header_muted
                },
                Color32::TRANSPARENT,
                pal.accent,
            )
        } else {
            (
                if *checked || hovered {
                    pal.text_primary
                } else {
                    pal.hairline
                },
                if *checked {
                    pal.primary_hover_bg
                } else {
                    pal.input_bg
                },
                pal.primary_hover_fg,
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

        let label_color = if on_dark_header && !hovered && !*checked {
            pal.header_subtle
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

fn icon_reorder_button(
    ui: &mut egui::Ui,
    icon: ReorderIcon,
    enabled: bool,
    pal: &Palette,
) -> Response {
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
                pal.hairline.gamma_multiply(0.5),
                pal.hairline,
            )
        } else if pressed {
            (pal.primary_hover_bg, pal.primary_hover_bg, pal.primary_hover_fg)
        } else if hovered {
            (pal.surface_alt, pal.text_primary, pal.text_primary)
        } else {
            (Color32::TRANSPARENT, pal.hairline, pal.text_primary)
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
                painter.line_segment(
                    [Pos2::new(c.x - 5.0, c.y - 5.0), Pos2::new(c.x + 5.0, c.y - 5.0)],
                    stroke,
                );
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
    pal: &Palette,
) -> Response {
    ui.scope(|ui| {
        let visuals = &mut ui.visuals_mut();
        visuals.extreme_bg_color = pal.input_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.hairline);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.text_secondary);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
        visuals.selection.stroke = Stroke::new(1.25, pal.text_primary);

        let v_pad = ((size.y - 20.0) * 0.5).clamp(6.0, 14.0) as i8;
        ui.add_sized(
            size,
            TextEdit::singleline(text)
                .font(font_sans(15.0))
                .text_color(pal.text_primary)
                .hint_text(
                    RichText::new(hint)
                        .font(font_sans(15.0))
                        .color(pal.text_muted),
                )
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
    pal: &Palette,
) -> Response {
    ui.scope(|ui| {
        apply_dark_input_visuals(ui, pal);
        let mut dv = egui::DragValue::new(value).range(range).speed(speed);
        if !suffix.is_empty() {
            dv = dv.suffix(suffix);
        }
        ui.add_sized([46.0, 28.0], dv)
    })
    .inner
}

fn dark_drag_value_u64(
    ui: &mut egui::Ui,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
    suffix: &str,
    pal: &Palette,
) -> Response {
    ui.scope(|ui| {
        apply_dark_input_visuals(ui, pal);
        ui.add_sized(
            [52.0, 28.0],
            egui::DragValue::new(value).range(range).suffix(suffix),
        )
    })
    .inner
}

fn canvas_speed_drag_value(
    ui: &mut egui::Ui,
    value: &mut f64,
    unlimited_label: &'static str,
    size: Vec2,
    pal: &Palette,
) -> Response {
    let is_limited = *value >= 0.05;
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        v.override_text_color = Some(if is_limited {
            pal.accent_text
        } else {
            pal.text_secondary
        });
        v.extreme_bg_color = pal.input_bg;
        v.widgets.inactive.bg_fill = pal.input_bg;
        v.widgets.inactive.weak_bg_fill = pal.input_bg;
        v.widgets.inactive.bg_stroke = Stroke::new(
            1.0,
            if is_limited { pal.accent } else { pal.hairline },
        );
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
        v.widgets.inactive.corner_radius = CornerRadius::same(3);

        v.widgets.hovered.bg_fill = pal.surface_alt;
        v.widgets.hovered.weak_bg_fill = pal.surface_alt;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.text_primary);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
        v.widgets.hovered.corner_radius = CornerRadius::same(3);

        v.widgets.active.bg_fill = pal.input_bg;
        v.widgets.active.weak_bg_fill = pal.input_bg;
        v.widgets.active.bg_stroke = Stroke::new(1.25, pal.accent);
        v.widgets.active.fg_stroke = Stroke::new(1.0, pal.text_primary);
        v.widgets.active.corner_radius = CornerRadius::same(3);

        ui.add_sized(
            size,
            egui::DragValue::new(value)
                .range(0.0..=1000.0)
                .speed(0.1)
                .fixed_decimals(1)
                .custom_formatter(move |n, _| {
                    if n < 0.05 {
                        unlimited_label.to_string()
                    } else {
                        format_speed_limit_mbps(n)
                    }
                })
                .custom_parser(|s| {
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        return Some(0.0);
                    }
                    let cleaned = trimmed
                        .replace(',', ".")
                        .replace("MB/s", "")
                        .replace("mb/s", "")
                        .replace("MB", "")
                        .replace("mb", "")
                        .trim()
                        .to_string();
                    cleaned.parse::<f64>().ok().map(|n| n.clamp(0.0, 1000.0))
                }),
        )
    })
    .inner
}

fn clear_limit_icon_button(ui: &mut egui::Ui, height: f32, pal: &Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(28.0, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let (fill, border, fg) = if pressed {
            (pal.primary_hover_bg, pal.primary_hover_bg, pal.primary_hover_fg)
        } else if hovered {
            (pal.surface_alt, pal.text_primary, pal.text_primary)
        } else {
            (Color32::TRANSPARENT, pal.hairline, pal.text_secondary)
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
        let r = 4.0;
        let stroke = Stroke::new(1.3, fg);
        painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)], stroke);
        painter.line_segment([Pos2::new(c.x - r, c.y + r), Pos2::new(c.x + r, c.y - r)], stroke);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn footer_link_button(ui: &mut egui::Ui, label: &str, pal: &Palette) -> Response {
    let font_id = font_sans(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id.clone(), pal.text_secondary);
    let desired = Vec2::new(galley.size().x + 4.0, 22.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let text_color = if hovered {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        let painter = ui.painter();
        let text_galley = painter.layout_no_wrap(label.to_string(), font_id, text_color);
        let text_pos = Pos2::new(
            rect.center().x - text_galley.size().x * 0.5,
            rect.center().y - text_galley.size().y * 0.5,
        );
        painter.galley(text_pos, text_galley, text_color);

        if hovered {
            painter.line_segment(
                [
                    Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                ],
                Stroke::new(1.0, pal.accent),
            );
        }
    }

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn apply_dark_input_visuals(ui: &mut egui::Ui, pal: &Palette) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(pal.header_fg);
    v.extreme_bg_color = pal.header_input_bg;
    v.widgets.inactive.bg_fill = pal.header_input_bg;
    v.widgets.inactive.weak_bg_fill = pal.header_input_bg;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.header_rule);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.header_fg);
    v.widgets.inactive.corner_radius = CornerRadius::same(3);
    v.widgets.hovered.bg_fill = pal.header_input_hover;
    v.widgets.hovered.weak_bg_fill = pal.header_input_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.header_fg);
    v.widgets.hovered.corner_radius = CornerRadius::same(3);
    v.widgets.active.bg_fill = pal.header_input_hover;
    v.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, pal.header_fg);
}

fn editorial_progress_bar(
    ui: &mut egui::Ui,
    fraction: f32,
    fill_color: Color32,
    track_color: Color32,
) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::ZERO, track_color);

        let clamped = fraction.clamp(0.0, 1.0);
        if clamped > 0.0 {
            let fill_w = (rect.width() * clamped).max(2.0);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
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

fn vertical_rule(ui: &mut egui::Ui, height: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().line_segment(
            [
                Pos2::new(rect.center().x, rect.top()),
                Pos2::new(rect.center().x, rect.bottom()),
            ],
            Stroke::new(1.0, color),
        );
    }
}

fn draw_accent_dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 2.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().circle_filled(rect.center(), radius, color);
    }
}

fn modal_frame(pal: &Palette) -> Frame {
    let border = if pal.is_dark {
        pal.hairline
    } else {
        pal.text_primary
    };
    Frame::new()
        .fill(pal.canvas_bg)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(1.0, border))
        .shadow(Shadow::NONE)
        .inner_margin(Margin::symmetric(28, 24))
}

fn dim_modal_backdrop(ctx: &egui::Context, id: &str, pal: &Palette) {
    let screen = ctx.screen_rect();
    let overlay = if pal.is_dark {
        Color32::from_rgba_unmultiplied(15, 13, 11, 185)
    } else {
        Color32::from_rgba_unmultiplied(41, 38, 34, 155)
    };
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::ZERO, overlay);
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

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "dm_sans_medium".to_owned());

    fonts.families.insert(
        FontFamily::Name(FONT_SANS_BOLD.into()),
        vec!["dm_sans_bold".to_owned(), "dm_sans_medium".to_owned()],
    );

    fonts.families.insert(
        FontFamily::Name(FONT_SERIF.into()),
        vec!["cormorant_light".to_owned(), "dm_sans_medium".to_owned()],
    );

    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, pal: &Palette) {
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

    let mut visuals = if pal.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = pal.canvas_bg;
    visuals.window_fill = pal.canvas_bg;
    visuals.window_stroke = Stroke::new(1.0, pal.hairline);
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.extreme_bg_color = pal.input_bg;
    visuals.faint_bg_color = pal.surface_alt;
    visuals.selection.bg_fill = pal.accent.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.25, pal.text_primary);

    visuals.widgets.noninteractive.bg_fill = pal.canvas_bg;
    visuals.widgets.noninteractive.weak_bg_fill = pal.canvas_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.hairline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;

    visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = pal.surface_alt;
    visuals.widgets.hovered.weak_bg_fill = pal.surface_alt;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.text_primary);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = pal.primary_hover_bg;
    visuals.widgets.active.weak_bg_fill = pal.primary_hover_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.primary_hover_bg);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.primary_hover_fg);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);
    visuals.widgets.active.expansion = 0.0;

    style.visuals = visuals;
    ctx.set_style(style);
}
