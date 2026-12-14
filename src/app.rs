use std::f32::consts::PI;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Order, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};
use egui_plot::{
    HLine, HoverPosition, Line, LineStyle, Plot, PlotBounds, PlotPoint, PlotPoints, Polygon, VLine,
};

use crate::hackrf::{DeviceStatus, SdrEngineHandle, SourceMode, SweepConfig, SweepFrame};
use crate::presets::{
    BandPreset, ChannelInfo, DjiVtxMode, MAX_FREQ_MHZ, MIN_FREQ_MHZ, OverlayGroup, OverlayOptions,
    VtxBandTable, WalksnailMode,
};
use crate::waterfall::{ColorPalette, WaterfallBuffer};

pub struct SdrSweeperApp {
    engine: SdrEngineHandle,
    config: SweepConfig,

    // Pending frequency input fields so user can type or drag smoothly
    input_start_mhz: f64,
    input_stop_mhz: f64,
    pluto_host_input: String,

    preset: BandPreset,
    overlay_opts: OverlayOptions,
    show_channel_overlay: bool,
    show_channel_bandwidth: bool,

    // Settings drawer toggle (closed by default during normal use)
    settings_open: bool,

    // Spectrum traces
    live_bins_db: Vec<f32>,
    ema_bins_db: Vec<f32>,
    decay_bins_db: Vec<f32>,
    peak_bins_db: Vec<f32>,
    last_decay_instant: Option<Instant>,
    frame_start_mhz: f64,
    frame_stop_mhz: f64,
    rbw_khz: f64,

    show_decay: bool,
    decay_secs: f32,
    show_ema: bool,
    ema_alpha: f32,
    show_peak_hold: bool,
    show_waterfall: bool,
    spectrum_split_ratio: f32,

    min_db: f32,
    max_db: f32,

    palette: ColorPalette,
    waterfall: WaterfallBuffer,

    // Aligned inner plot horizontal bounds from previous/current frame so waterfall aligns 1:1
    last_plot_x_range: Option<(f32, f32)>,

    // Debounce timer so continuous trackpad/wheel zooming retunes HackRF smoothly once scrolling pauses
    pending_zoom_commit: Option<Instant>,
}

impl SdrSweeperApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let preset = BandPreset::Custom;
        let (start_mhz, stop_mhz) = preset.default_range_mhz().unwrap_or((5645.0, 5945.0));

        let config = SweepConfig {
            source_mode: SourceMode::AutoHackRf,
            start_mhz,
            stop_mhz,
            lna_gain_db: 24,
            vga_gain_db: 24,
            rf_amp_enable: false,
            bias_tee_enable: false,
            pluto_host: String::from("192.168.2.1"),
            pluto_gain_db: 40,
            fft_size: 1024,
            paused: false,
        };

        let engine = SdrEngineHandle::spawn(config.clone(), cc.egui_ctx.clone());
        let palette = ColorPalette::Turbo;

        Self {
            engine,
            config,
            input_start_mhz: start_mhz,
            input_stop_mhz: stop_mhz,
            pluto_host_input: String::from("192.168.2.1"),
            preset,
            overlay_opts: OverlayOptions::default(),
            show_channel_overlay: true,
            show_channel_bandwidth: true,
            settings_open: false,
            live_bins_db: Vec::new(),
            ema_bins_db: Vec::new(),
            decay_bins_db: Vec::new(),
            peak_bins_db: Vec::new(),
            last_decay_instant: None,
            frame_start_mhz: start_mhz,
            frame_stop_mhz: stop_mhz,
            rbw_khz: 19.53,
            show_decay: true,
            decay_secs: 5.0,
            show_ema: false,
            ema_alpha: 0.28,
            show_peak_hold: false,
            show_waterfall: true,
            spectrum_split_ratio: 0.46,
            min_db: -85.0,
            max_db: -15.0,
            palette,
            waterfall: WaterfallBuffer::new(1024, 260, palette),
            last_plot_x_range: None,
            pending_zoom_commit: None,
        }
    }

    fn apply_frequency_range(&mut self, start_mhz: f64, stop_mhz: f64) {
        let mut s = start_mhz.clamp(MIN_FREQ_MHZ, MAX_FREQ_MHZ - 1.0);
        let mut e = stop_mhz.clamp(MIN_FREQ_MHZ + 1.0, MAX_FREQ_MHZ);
        if e <= s + 0.5 {
            e = (s + 1.0).min(MAX_FREQ_MHZ);
            if e <= s {
                s = (e - 1.0).max(MIN_FREQ_MHZ);
            }
        }

        self.input_start_mhz = s;
        self.input_stop_mhz = e;

        self.pending_zoom_commit = None;

        if (self.config.start_mhz - s).abs() > 1e-4 || (self.config.stop_mhz - e).abs() > 1e-4 {
            self.config.start_mhz = s;
            self.config.stop_mhz = e;
            self.frame_start_mhz = s;
            self.frame_stop_mhz = e;
            self.live_bins_db.clear();
            self.ema_bins_db.clear();
            self.decay_bins_db.clear();
            self.peak_bins_db.clear();
            self.last_decay_instant = None;
            self.waterfall.clear();
            self.engine.update_config(self.config.clone());
        }
    }

    fn select_preset(&mut self, preset: BandPreset) {
        self.preset = preset;
        self.overlay_opts.enable_for_preset(preset);
        if let Some((s, e)) = preset.default_range_mhz() {
            self.apply_frequency_range(s, e);
        }
    }

    fn ingest_frame(&mut self, frame: SweepFrame) {
        // Ignore stale frames from a previous sweep span
        if (frame.start_mhz - self.config.start_mhz).abs() > 0.5
            || (frame.stop_mhz - self.config.stop_mhz).abs() > 0.5
        {
            return;
        }

        self.frame_start_mhz = frame.start_mhz;
        self.frame_stop_mhz = frame.stop_mhz;
        self.rbw_khz = frame.rbw_khz;

        let now = Instant::now();
        let dt = self
            .last_decay_instant
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.0, 0.5))
            .unwrap_or(0.033);
        self.last_decay_instant = Some(now);

        let n = frame.bins_db.len();
        if self.decay_bins_db.len() != n {
            self.decay_bins_db = frame.bins_db.clone();
        } else {
            let release = if self.decay_secs <= 0.05 {
                1.0
            } else {
                (1.0 - (-3.5 * dt / self.decay_secs).exp()).clamp(0.0, 1.0)
            };
            for (dec, &val) in self.decay_bins_db.iter_mut().zip(frame.bins_db.iter()) {
                if val >= *dec {
                    *dec = val;
                } else {
                    *dec += (val - *dec) * release;
                }
            }
        }

        if self.ema_bins_db.len() != n {
            self.ema_bins_db = frame.bins_db.clone();
        } else {
            let a = self.ema_alpha.clamp(0.02, 1.0);
            for (ema, &val) in self.ema_bins_db.iter_mut().zip(frame.bins_db.iter()) {
                *ema = *ema * (1.0 - a) + val * a;
            }
        }

        if self.peak_bins_db.len() != n {
            self.peak_bins_db = frame.bins_db.clone();
        } else {
            for (pk, &val) in self.peak_bins_db.iter_mut().zip(frame.bins_db.iter()) {
                if val > *pk {
                    *pk = val;
                }
            }
        }

        self.waterfall.push_spectrum(&frame.bins_db);
        self.live_bins_db = frame.bins_db;
    }

    fn current_status(&self) -> DeviceStatus {
        self.engine
            .status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn visible_channels(&self) -> Vec<ChannelInfo> {
        if !self.show_channel_overlay {
            return Vec::new();
        }
        let s = self.config.start_mhz;
        let e = self.config.stop_mhz;
        self.overlay_opts
            .collect_channels()
            .into_iter()
            .filter(|ch| {
                let half_bw = ch.bandwidth_mhz * 0.5;
                (ch.center_mhz + half_bw) >= s && (ch.center_mhz - half_bw) <= e
            })
            .collect()
    }

    fn find_peak(&self) -> Option<(f64, f32)> {
        if self.live_bins_db.is_empty() {
            return None;
        }
        let src = if self.show_decay && self.decay_bins_db.len() == self.live_bins_db.len() {
            &self.decay_bins_db
        } else if self.show_ema && self.ema_bins_db.len() == self.live_bins_db.len() {
            &self.ema_bins_db
        } else {
            &self.live_bins_db
        };
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &v) in src.iter().enumerate() {
            if v > best_val {
                best_val = v;
                best_idx = i;
            }
        }
        let span = (self.frame_stop_mhz - self.frame_start_mhz).max(0.001);
        let denom = (src.len().saturating_sub(1)).max(1) as f64;
        let freq = self.frame_start_mhz + (best_idx as f64 / denom) * span;
        Some((freq, best_val))
    }

    fn handle_custom_scroll_zoom(
        &mut self,
        ctx: &egui::Context,
        area_rect: Rect,
        hover_pos: Option<Pos2>,
    ) {
        if self.preset != BandPreset::Custom || area_rect.width() <= 1.0 {
            return;
        }

        // Support both desktop mouse/trackpad scroll and Android two-finger pinch-to-zoom
        let (anchor_pos, zoom_factor) = if let Some(mt) = ctx.input(|i| i.multi_touch()) {
            if (mt.zoom_delta - 1.0).abs() < 0.002 || !area_rect.contains(mt.center_pos) {
                return;
            }
            (mt.center_pos, (1.0 / mt.zoom_delta as f64).clamp(0.5, 2.0))
        } else {
            let Some(pos) = hover_pos else {
                return;
            };
            if !area_rect.contains(pos) {
                return;
            }
            let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() < 0.01 {
                return;
            }
            (pos, (-scroll_y as f64 * 0.003).exp().clamp(0.5, 2.0))
        };

        let s = self.config.start_mhz;
        let e = self.config.stop_mhz.max(s + 1.0);
        let span = e - s;
        let t = ((anchor_pos.x - area_rect.left()) / area_rect.width()).clamp(0.0, 1.0) as f64;
        let f_cursor = s + t * span;

        let new_span = (span * zoom_factor).clamp(2.0, MAX_FREQ_MHZ - MIN_FREQ_MHZ);

        let mut new_s = f_cursor - t * new_span;
        let mut new_e = new_s + new_span;
        if new_s < MIN_FREQ_MHZ {
            new_s = MIN_FREQ_MHZ;
            new_e = (new_s + new_span).min(MAX_FREQ_MHZ);
        }
        if new_e > MAX_FREQ_MHZ {
            new_e = MAX_FREQ_MHZ;
            new_s = (new_e - new_span).max(MIN_FREQ_MHZ);
        }

        let new_s = (new_s * 10.0).round() / 10.0;
        let new_e = ((new_e * 10.0).round() / 10.0)
            .max(new_s + 1.0)
            .min(MAX_FREQ_MHZ);

        if (self.config.start_mhz - new_s).abs() > 1e-4
            || (self.config.stop_mhz - new_e).abs() > 1e-4
        {
            self.config.start_mhz = new_s;
            self.config.stop_mhz = new_e;
            self.input_start_mhz = new_s;
            self.input_stop_mhz = new_e;
            self.pending_zoom_commit = Some(Instant::now());
            ctx.request_repaint();
        }
    }

    fn commit_pending_range(&mut self) {
        self.pending_zoom_commit = None;
        self.frame_start_mhz = self.config.start_mhz;
        self.frame_stop_mhz = self.config.stop_mhz;
        self.live_bins_db.clear();
        self.ema_bins_db.clear();
        self.decay_bins_db.clear();
        self.peak_bins_db.clear();
        self.last_decay_instant = None;
        self.waterfall.clear();
        self.engine.update_config(self.config.clone());
    }

    fn handle_drag_pan(
        &mut self,
        ctx: &egui::Context,
        area_rect: Rect,
        resp: &egui::Response,
    ) {
        if area_rect.width() <= 1.0 {
            return;
        }

        if resp.dragged_by(egui::PointerButton::Primary) {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            let dx = resp.drag_delta().x;
            if dx.abs() > 0.05 {
                let s = self.config.start_mhz;
                let e = self.config.stop_mhz.max(s + 1.0);
                let span = (e - s).min(MAX_FREQ_MHZ - MIN_FREQ_MHZ);
                let delta_mhz = -(dx as f64 / area_rect.width() as f64) * span;

                let max_start = (MAX_FREQ_MHZ - span).max(MIN_FREQ_MHZ);
                let new_s = (s + delta_mhz).clamp(MIN_FREQ_MHZ, max_start);
                let new_e = (new_s + span).min(MAX_FREQ_MHZ);

                if (self.config.start_mhz - new_s).abs() > 1e-4
                    || (self.config.stop_mhz - new_e).abs() > 1e-4
                {
                    self.preset = BandPreset::Custom;
                    self.config.start_mhz = new_s;
                    self.config.stop_mhz = new_e;
                    self.input_start_mhz = (new_s * 10.0).round() / 10.0;
                    self.input_stop_mhz = (new_e * 10.0).round() / 10.0;
                    self.pending_zoom_commit = Some(Instant::now());
                    ctx.request_repaint();
                }
            }
        }

        if resp.drag_stopped_by(egui::PointerButton::Primary) && self.pending_zoom_commit.is_some()
        {
            self.commit_pending_range();
        }
    }

    fn matching_channel_tags(channels: &[ChannelInfo], freq_mhz: f64, min_tol_mhz: f64) -> String {
        let mut hits: Vec<(&str, f64)> = Vec::new();
        for ch in channels {
            let tol = (ch.bandwidth_mhz * 0.45).max(min_tol_mhz);
            let dist = (ch.center_mhz - freq_mhz).abs();
            if dist <= tol {
                hits.push((ch.name, dist));
            }
        }
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        hits.truncate(3);
        if hits.is_empty() {
            String::new()
        } else {
            let joined = hits
                .into_iter()
                .map(|(n, _)| n)
                .collect::<Vec<_>>()
                .join(" / ");
            format!(" [{}]", joined)
        }
    }
}

impl eframe::App for SdrSweeperApp {
    fn ui(&mut self, root_ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root_ui.ctx().clone();
        if let Some(last_scroll) = self.pending_zoom_commit {
            if last_scroll.elapsed() >= Duration::from_millis(120) {
                self.commit_pending_range();
            } else {
                ctx.request_repaint_after(Duration::from_millis(30));
            }
        }

        if let Some(frame) = self.engine.poll_latest_frame() {
            self.ingest_frame(frame);
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.settings_open {
            self.settings_open = false;
        }

        let status = self.current_status();
        let channels = self.visible_channels();
        let peak_info = self.find_peak();

        let (ins_l, ins_t, ins_r, ins_b) = crate::android_safe_insets_pts(ctx.pixels_per_point());

        let panel_frame = egui::Frame::NONE
            .fill(Color32::BLACK)
            .inner_margin(egui::Margin {
                left: (12.0 + ins_l).clamp(0.0, 120.0).round() as i8,
                right: (12.0 + ins_r).clamp(0.0, 120.0).round() as i8,
                top: (46.0 + ins_t).clamp(0.0, 120.0).round() as i8,
                bottom: (10.0 + ins_b).clamp(0.0, 120.0).round() as i8,
            });

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(root_ui, |ui| {
                let avail = ui.available_size();
                if self.show_waterfall {
                    let splitter_h = 8.0;
                    let usable_h = (avail.y - splitter_h).max(200.0);
                    let min_spec_h = 110.0f32.min(usable_h * 0.5);
                    let min_wf_h = 90.0f32.min(usable_h * 0.5);
                    let spectrum_height = (usable_h * self.spectrum_split_ratio)
                        .clamp(min_spec_h, (usable_h - min_wf_h).max(min_spec_h));
                    let waterfall_height = (usable_h - spectrum_height).max(min_wf_h);

                    ui.allocate_ui(Vec2::new(avail.x, spectrum_height), |spec_ui| {
                        self.draw_spectrum_plot(spec_ui, &channels, peak_info);
                    });

                    // Draggable horizontal splitter between spectrum graph and waterfall
                    let (split_rect, split_resp) = ui.allocate_exact_size(
                        Vec2::new(avail.x, splitter_h),
                        Sense::click_and_drag(),
                    );
                    if split_resp.hovered() || split_resp.dragged() {
                        ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if split_resp.dragged() {
                        let new_spec_h = (spectrum_height + split_resp.drag_delta().y)
                            .clamp(min_spec_h, (usable_h - min_wf_h).max(min_spec_h));
                        self.spectrum_split_ratio = (new_spec_h / usable_h).clamp(0.12, 0.88);
                    }
                    if split_resp.double_clicked() {
                        self.spectrum_split_ratio = 0.46;
                    }

                    let line_color = if split_resp.dragged() {
                        Color32::from_rgb(88, 186, 255)
                    } else if split_resp.hovered() {
                        Color32::from_rgb(76, 128, 178)
                    } else {
                        Color32::from_rgb(30, 38, 52)
                    };
                    let grip_color = if split_resp.dragged() {
                        Color32::from_rgb(130, 212, 255)
                    } else if split_resp.hovered() {
                        Color32::from_rgb(115, 175, 230)
                    } else {
                        Color32::from_rgb(66, 82, 105)
                    };
                    let cy = split_rect.center().y;
                    let cx = split_rect.center().x;
                    ui.painter().line_segment(
                        [Pos2::new(split_rect.left(), cy), Pos2::new(split_rect.right(), cy)],
                        Stroke::new(1.0, line_color),
                    );
                    ui.painter().line_segment(
                        [Pos2::new(cx - 22.0, cy), Pos2::new(cx + 22.0, cy)],
                        Stroke::new(2.5, grip_color),
                    );

                    ui.allocate_ui(Vec2::new(avail.x, waterfall_height), |wf_ui| {
                        self.draw_waterfall_view(wf_ui, &ctx, &channels);
                    });
                } else {
                    ui.allocate_ui(avail, |spec_ui| {
                        self.draw_spectrum_plot(spec_ui, &channels, peak_info);
                    });
                }
            });

        // Top HUD bar + top-right vector gear icon button
        self.draw_top_hud_and_gear_button(&ctx, &status, peak_info);

        // Collapsible settings drawer (only rendered when gear icon is clicked)
        if self.settings_open {
            self.draw_settings_drawer(&ctx, &status);
        }
    }
}

impl SdrSweeperApp {
    fn draw_spectrum_plot(
        &mut self,
        ui: &mut Ui,
        channels: &[ChannelInfo],
        peak_info: Option<(f64, f32)>,
    ) {
        let start_mhz = self.config.start_mhz;
        let stop_mhz = self.config.stop_mhz.max(start_mhz + 1.0);
        let min_db = self.min_db as f64;
        let max_db = self.max_db as f64;

        let right_colorbar_gutter = if self.show_waterfall { 54.0 } else { 12.0 };
        let plot_width = (ui.available_width() - right_colorbar_gutter).max(200.0);
        let plot_height = ui.available_height();

        let plot = Plot::new("sdr_spectrum_plot")
            .width(plot_width)
            .height(plot_height)
            .allow_zoom(false)
            .allow_drag(false)
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .allow_axis_zoom_drag(false)
            .allow_double_click_reset(false)
            .show_axes([true, true])
            .show_grid([true, true])
            .y_axis_min_width(44.0)
            .x_axis_label("")
            .y_axis_formatter(|mark, _range| format!("{:.0} dB", mark.value))
            .x_axis_formatter(|mark, _range| {
                if mark.value >= 1000.0 {
                    format!("{:.0}", mark.value)
                } else {
                    format!("{:.1}", mark.value)
                }
            })
            .label_formatter(|hover| match hover {
                HoverPosition::NearDataPoint { position, .. }
                | HoverPosition::Elsewhere { position } => {
                    Some(format!("{:.3} MHz\n{:.1} dBFS", position.x, position.y))
                }
            });

        let plot_resp = plot.show(ui, |plot_ui| {
            plot_ui.set_plot_bounds(PlotBounds::from_min_max(
                [start_mhz, min_db],
                [stop_mhz, max_db],
            ));

            // Channel bandwidth shading & center lines
            for ch in channels {
                let (r, g, b) = group_rgb(ch.group);
                if self.show_channel_bandwidth && ch.bandwidth_mhz > 0.0 {
                    let half = ch.bandwidth_mhz * 0.5;
                    let x0 = (ch.center_mhz - half).max(start_mhz);
                    let x1 = (ch.center_mhz + half).min(stop_mhz);
                    if x1 > x0 {
                        let fill_alpha = if ch.primary { 14 } else { 8 };
                        let poly = Polygon::new(
                            ch.name,
                            vec![[x0, min_db], [x1, min_db], [x1, max_db], [x0, max_db]],
                        )
                        .fill_color(Color32::from_rgba_unmultiplied(r, g, b, fill_alpha))
                        .stroke(Stroke::new(
                            0.5,
                            Color32::from_rgba_unmultiplied(r, g, b, 28),
                        ));
                        plot_ui.polygon(poly);
                    }
                }

                let line_color = if ch.primary {
                    Color32::from_rgba_unmultiplied(r, g, b, 115)
                } else {
                    Color32::from_rgba_unmultiplied(130, 155, 185, 65)
                };
                plot_ui.vline(
                    VLine::new(ch.name, ch.center_mhz)
                        .color(line_color)
                        .style(LineStyle::Dashed { length: 5.0 }),
                );
            }

            // Reference dB guide line
            plot_ui.hline(
                HLine::new("Ref -50 dB", -50.0)
                    .color(Color32::from_rgba_unmultiplied(120, 135, 155, 35))
                    .style(LineStyle::Dotted { spacing: 4.0 }),
            );

            let n = self.live_bins_db.len();
            if n >= 2 {
                let f0 = self.frame_start_mhz;
                let span = (self.frame_stop_mhz - self.frame_start_mhz).max(0.001);
                let inv = 1.0 / (n - 1) as f64;

                if self.show_peak_hold && self.peak_bins_db.len() == n {
                    let pts: PlotPoints<'_> = self
                        .peak_bins_db
                        .iter()
                        .enumerate()
                        .map(|(i, &db)| [f0 + (i as f64 * inv) * span, db as f64])
                        .collect();
                    plot_ui.line(
                        Line::new("Peak Hold", pts)
                            .color(Color32::from_rgba_unmultiplied(245, 92, 92, 165))
                            .width(1.1),
                    );
                }

                // Live trace
                let live_pts: PlotPoints<'_> = self
                    .live_bins_db
                    .iter()
                    .enumerate()
                    .map(|(i, &db)| [f0 + (i as f64 * inv) * span, db as f64])
                    .collect();
                let has_overlay_trace = self.show_decay || self.show_ema;
                let live_color = if has_overlay_trace {
                    Color32::from_rgba_unmultiplied(56, 195, 255, 115)
                } else {
                    Color32::from_rgb(56, 208, 255)
                };
                plot_ui.line(
                    Line::new("Live", live_pts)
                        .color(live_color)
                        .width(if has_overlay_trace { 1.0 } else { 1.5 }),
                );

                if self.show_decay && self.decay_bins_db.len() == n {
                    let decay_pts: PlotPoints<'_> = self
                        .decay_bins_db
                        .iter()
                        .enumerate()
                        .map(|(i, &db)| [f0 + (i as f64 * inv) * span, db as f64])
                        .collect();
                    plot_ui.line(
                        Line::new(format!("Decay {:.1}s", self.decay_secs), decay_pts)
                            .color(Color32::from_rgb(250, 196, 56))
                            .width(1.7),
                    );
                }

                if self.show_ema && self.ema_bins_db.len() == n {
                    let ema_pts: PlotPoints<'_> = self
                        .ema_bins_db
                        .iter()
                        .enumerate()
                        .map(|(i, &db)| [f0 + (i as f64 * inv) * span, db as f64])
                        .collect();
                    plot_ui.line(
                        Line::new("Average", ema_pts)
                            .color(Color32::from_rgb(92, 232, 152))
                            .width(1.5),
                    );
                }
            }
        });

        let inner_rect = *plot_resp.transform.frame();
        self.last_plot_x_range = Some((inner_rect.left(), inner_rect.right()));

        if plot_resp.response.hovered() {
            self.handle_custom_scroll_zoom(ui.ctx(), inner_rect, plot_resp.response.hover_pos());
        }
        self.handle_drag_pan(ui.ctx(), inner_rect, &plot_resp.response);

        // Paint bandwidth-matched channel bars (falling back to compact text width when BW is tiny)
        let painter = ui.painter().with_clip_rect(inner_rect);
        let badge_h = 16.0f32;
        let row_pitch = badge_h + 3.0;

        // Assign dynamic sub-rows only for groups that actually have channels visible in this viewport
        let mut row_ends: Vec<f32> = Vec::new();
        let mut group_row_ranges: Vec<(OverlayGroup, usize, usize)> = Vec::new();

        if self.show_channel_overlay {
            for &grp in &OverlayGroup::ALL_ORDERED {
                let grp_chans: Vec<&ChannelInfo> =
                    channels.iter().filter(|c| c.group == grp).collect();
                if grp_chans.is_empty() {
                    continue;
                }
                let has_overlap = grp_chans.windows(2).any(|w| {
                    let right_0 = w[0].center_mhz + w[0].bandwidth_mhz * 0.5;
                    let left_1 = w[1].center_mhz - w[1].bandwidth_mhz * 0.5;
                    right_0 > left_1 + 0.2
                }) || (grp == OverlayGroup::Wifi24G && grp_chans.len() > 3);
                let start_row = row_ends.len();
                let count = if has_overlap { 2 } else { 1 };
                row_ends.resize(start_row + count, -10_000.0);
                group_row_ranges.push((grp, start_row, start_row + count));
            }
        }

        for ch in channels {
            let half_bw = ch.bandwidth_mhz * 0.5;
            if ch.center_mhz + half_bw < start_mhz || ch.center_mhz - half_bw > stop_mhz {
                continue;
            }

            let x_center = plot_resp
                .transform
                .position_from_point(&PlotPoint::new(ch.center_mhz, max_db))
                .x;

            let (bw_left, bw_px) = if ch.bandwidth_mhz > 0.0 {
                let raw_l = plot_resp
                    .transform
                    .position_from_point(&PlotPoint::new(ch.center_mhz - half_bw, max_db))
                    .x;
                let raw_r = plot_resp
                    .transform
                    .position_from_point(&PlotPoint::new(ch.center_mhz + half_bw, max_db))
                    .x;
                let cl = raw_l.clamp(inner_rect.left() + 1.0, inner_rect.right() - 1.0);
                let cr = raw_r.clamp(inner_rect.left() + 1.0, inner_rect.right() - 1.0);
                (cl, (cr - cl).max(0.0))
            } else {
                (x_center, 0.0)
            };

            let (r, g, b) = group_rgb(ch.group);
            let text_color = if ch.primary {
                Color32::from_rgb(
                    ((r as u16 + 255) / 2) as u8,
                    ((g as u16 + 255) / 2) as u8,
                    ((b as u16 + 255) / 2) as u8,
                )
            } else {
                Color32::from_rgb(165, 185, 205)
            };

            let font = FontId::proportional(if ch.primary { 10.5 } else { 10.0 });
            let show_freq_num = (stop_mhz - start_mhz) <= 350.0 && ch.primary;
            let full_label = if show_freq_num {
                if (ch.center_mhz.fract()).abs() > 0.05 {
                    format!("{} {:.1}", ch.name, ch.center_mhz)
                } else {
                    format!("{} {:.0}", ch.name, ch.center_mhz)
                }
            } else {
                ch.name.to_string()
            };

            let full_galley = painter.layout_no_wrap(full_label, font.clone(), text_color);
            let short_galley =
                painter.layout_no_wrap(ch.name.to_string(), font.clone(), text_color);
            let full_min_w = full_galley.size().x + 6.0;
            let short_min_w = short_galley.size().x + 6.0;

            // Match label box width to true RF bandwidth whenever possible; fall back to text width when BW is too narrow
            let (mut galley, mut left_x, mut badge_w, is_true_bw) = if bw_px >= full_min_w {
                (full_galley, bw_left, bw_px, true)
            } else if bw_px >= short_min_w {
                (short_galley.clone(), bw_left, bw_px, true)
            } else {
                let lx = (x_center - full_min_w * 0.5)
                    .clamp(inner_rect.left() + 1.0, inner_rect.right() - full_min_w - 1.0);
                (full_galley, lx, full_min_w, false)
            };

            let candidate_range = group_row_ranges
                .iter()
                .find(|&&(grp, _, _)| grp == ch.group)
                .map(|&(_, r0, r1)| r0..r1)
                .unwrap_or(0..row_ends.len());

            let mut placed_row = None;
            for row_idx in candidate_range.clone() {
                if left_x >= row_ends[row_idx] + 1.0 {
                    row_ends[row_idx] = left_x + badge_w;
                    placed_row = Some(row_idx);
                    break;
                }
            }

            // If fallback text pill collided with previous pill, shrink to compact channel name
            if placed_row.is_none() && !is_true_bw {
                galley = short_galley;
                badge_w = galley.size().x + 6.0;
                left_x = (x_center - badge_w * 0.5)
                    .clamp(inner_rect.left() + 1.0, inner_rect.right() - badge_w - 1.0);
                for row_idx in candidate_range {
                    if left_x >= row_ends[row_idx] + 1.0 {
                        row_ends[row_idx] = left_x + badge_w;
                        placed_row = Some(row_idx);
                        break;
                    }
                }
            }

            if let Some(row_idx) = placed_row {
                let y = inner_rect.top() + 5.0 + (row_idx as f32) * row_pitch;
                let badge_rect =
                    Rect::from_min_size(Pos2::new(left_x, y), Vec2::new(badge_w, badge_h));
                let bg = if ch.primary {
                    Color32::from_rgba_unmultiplied(r / 5, g / 5, b / 5, 210)
                } else {
                    Color32::from_rgba_unmultiplied(20, 28, 42, 185)
                };
                let border = if ch.primary {
                    Color32::from_rgba_unmultiplied(r, g, b, 175)
                } else {
                    Color32::from_rgba_unmultiplied(100, 125, 155, 95)
                };
                painter.rect(
                    badge_rect,
                    CornerRadius::same(if is_true_bw { 2 } else { 3 }),
                    bg,
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );

                // Subtle center-frequency tick at bottom of wide bandwidth bars
                if is_true_bw && x_center >= badge_rect.left() && x_center <= badge_rect.right() {
                    painter.line_segment(
                        [
                            Pos2::new(x_center, badge_rect.bottom() - 3.0),
                            Pos2::new(x_center, badge_rect.bottom()),
                        ],
                        Stroke::new(1.5, Color32::from_rgba_unmultiplied(r, g, b, 235)),
                    );
                }

                let text_pos = Pos2::new(
                    (badge_rect.center().x - galley.size().x * 0.5).max(badge_rect.left() + 2.0),
                    badge_rect.center().y - galley.size().y * 0.5,
                );
                painter.galley(text_pos, galley, Color32::WHITE);
            }
        }

        // Peak marker indicator on the live/EMA spectrum
        if let Some((pk_freq, pk_db)) = peak_info {
            let pk_pos = plot_resp
                .transform
                .position_from_point(&PlotPoint::new(pk_freq, pk_db as f64));
            if inner_rect.contains(pk_pos) {
                painter.circle_filled(pk_pos, 3.5, Color32::from_rgb(255, 110, 90));
                painter.circle_stroke(
                    pk_pos,
                    5.5,
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 140, 110, 180)),
                );
            }
        }
    }

    fn draw_waterfall_view(&mut self, ui: &mut Ui, ctx: &egui::Context, channels: &[ChannelInfo]) {
        let full_rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(full_rect, Sense::click_and_drag());

        let bottom_axis_h = 22.0;
        let (wf_left, wf_right) = match self.last_plot_x_range {
            Some((l, r)) if r > l + 50.0 => (l, r),
            _ => (full_rect.left() + 48.0, full_rect.right() - 54.0),
        };

        let wf_rect = Rect::from_min_max(
            Pos2::new(wf_left, full_rect.top()),
            Pos2::new(wf_right, (full_rect.bottom() - bottom_axis_h).max(full_rect.top() + 20.0)),
        );

        let min_db = self.min_db;
        let max_db = self.max_db;
        let palette = self.palette;
        let tex_id = self.waterfall.texture(ctx, min_db, max_db, palette).id();

        let painter = ui.painter();

        // Background behind left margin & waterfall
        painter.rect_filled(
            wf_rect,
            CornerRadius::ZERO,
            Color32::BLACK,
        );

        // Draw waterfall texture
        painter.image(
            tex_id,
            wf_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );

        let start_mhz = self.config.start_mhz;
        let stop_mhz = self.config.stop_mhz.max(start_mhz + 1.0);
        let span_mhz = stop_mhz - start_mhz;

        // Overlay subtle channel center lines & top tick markers on the waterfall
        let wf_clip = painter.with_clip_rect(wf_rect);
        for ch in channels {
            if ch.center_mhz < start_mhz || ch.center_mhz > stop_mhz {
                continue;
            }
            let norm_x = ((ch.center_mhz - start_mhz) / span_mhz) as f32;
            let x = wf_rect.left() + norm_x * wf_rect.width();

            let (r, g, b) = group_rgb(ch.group);
            let guide_alpha = if ch.primary { 52 } else { 26 };
            wf_clip.line_segment(
                [Pos2::new(x, wf_rect.top()), Pos2::new(x, wf_rect.bottom())],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(r, g, b, guide_alpha)),
            );
            wf_clip.line_segment(
                [Pos2::new(x, wf_rect.top()), Pos2::new(x, wf_rect.top() + 7.0)],
                Stroke::new(2.0, Color32::from_rgba_unmultiplied(r, g, b, 200)),
            );
        }

        // Waterfall border
        painter.rect_stroke(
            wf_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgb(42, 54, 72)),
            StrokeKind::Inside,
        );

        // Left Y-label ("WATERFALL")
        painter.text(
            Pos2::new(wf_rect.left() - 8.0, wf_rect.top() + 10.0),
            Align2::RIGHT_TOP,
            "WF",
            FontId::monospace(10.5),
            Color32::from_rgb(120, 138, 160),
        );

        // Bottom frequency ticks aligned with waterfall & spectrum
        let num_ticks = 8usize;
        for i in 0..=num_ticks {
            let frac = i as f32 / num_ticks as f32;
            let x = wf_rect.left() + frac * wf_rect.width();
            let f_mhz = start_mhz + (frac as f64) * span_mhz;
            painter.line_segment(
                [
                    Pos2::new(x, wf_rect.bottom()),
                    Pos2::new(x, wf_rect.bottom() + 4.0),
                ],
                Stroke::new(1.0, Color32::from_rgb(85, 100, 122)),
            );
            let label = if span_mhz >= 100.0 {
                format!("{:.0} MHz", f_mhz)
            } else {
                format!("{:.2} MHz", f_mhz)
            };
            let align = if i == 0 {
                Align2::LEFT_TOP
            } else if i == num_ticks {
                Align2::RIGHT_TOP
            } else {
                Align2::CENTER_TOP
            };
            painter.text(
                Pos2::new(x, wf_rect.bottom() + 5.0),
                align,
                label,
                FontId::monospace(10.5),
                Color32::from_rgb(150, 166, 188),
            );
        }

        // Right-side dB colorbar scale
        let bar_left = wf_rect.right() + 10.0;
        let bar_rect = Rect::from_min_max(
            Pos2::new(bar_left, wf_rect.top()),
            Pos2::new((bar_left + 12.0).min(full_rect.right() - 2.0), wf_rect.bottom()),
        );
        if bar_rect.width() >= 4.0 {
            let steps = 48usize;
            let step_h = bar_rect.height() / steps as f32;
            for s in 0..steps {
                let norm = 1.0 - (s as f32 / (steps - 1) as f32);
                let y0 = bar_rect.top() + s as f32 * step_h;
                let sub = Rect::from_min_max(
                    Pos2::new(bar_rect.left(), y0),
                    Pos2::new(bar_rect.right(), y0 + step_h + 0.8),
                );
                painter.rect_filled(sub, CornerRadius::ZERO, palette.map_norm(norm));
            }
            painter.rect_stroke(
                bar_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::from_rgb(55, 68, 88)),
                StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(bar_rect.right() + 4.0, bar_rect.top()),
                Align2::LEFT_TOP,
                format!("{:.0}", max_db),
                FontId::monospace(9.5),
                Color32::from_rgb(145, 160, 180),
            );
            painter.text(
                Pos2::new(bar_rect.right() + 4.0, bar_rect.bottom()),
                Align2::LEFT_BOTTOM,
                format!("{:.0}", min_db),
                FontId::monospace(9.5),
                Color32::from_rgb(145, 160, 180),
            );
        }

        // Waterfall hover crosshair, scroll zoom & left-click drag pan
        if response.hovered() {
            self.handle_custom_scroll_zoom(ctx, wf_rect, response.hover_pos());
        }
        self.handle_drag_pan(ctx, wf_rect, &response);
        if let Some(pos) = response.hover_pos() {
            if wf_rect.contains(pos) {
                let norm_x = ((pos.x - wf_rect.left()) / wf_rect.width()).clamp(0.0, 1.0);
                let norm_y = ((pos.y - wf_rect.top()) / wf_rect.height()).clamp(0.0, 1.0);
                let hover_mhz = start_mhz + (norm_x as f64) * span_mhz;

                painter.line_segment(
                    [
                        Pos2::new(pos.x, wf_rect.top()),
                        Pos2::new(pos.x, wf_rect.bottom()),
                    ],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
                );
                painter.line_segment(
                    [
                        Pos2::new(wf_rect.left(), pos.y),
                        Pos2::new(wf_rect.right(), pos.y),
                    ],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 75)),
                );

                let ch_tag = Self::matching_channel_tags(channels, hover_mhz, span_mhz * 0.012);

                let db_str = self
                    .waterfall
                    .sample_db_at(norm_x, norm_y)
                    .map(|d| format!(" | {:.1} dBFS", d))
                    .unwrap_or_default();

                let tip = format!("{:.3} MHz{}{}", hover_mhz, ch_tag, db_str);
                let galley = painter.layout_no_wrap(
                    tip,
                    FontId::monospace(11.0),
                    Color32::from_rgb(235, 242, 250),
                );
                let tip_size = galley.size() + Vec2::new(12.0, 8.0);
                let mut tip_pos = pos + Vec2::new(12.0, -tip_size.y - 8.0);
                if tip_pos.x + tip_size.x > wf_rect.right() {
                    tip_pos.x = pos.x - tip_size.x - 12.0;
                }
                if tip_pos.y < wf_rect.top() {
                    tip_pos.y = pos.y + 12.0;
                }
                let tip_rect = Rect::from_min_size(tip_pos, tip_size);
                painter.rect(
                    tip_rect,
                    CornerRadius::same(2),
                    Color32::from_rgba_unmultiplied(12, 18, 28, 232),
                    Stroke::new(1.0, Color32::from_rgb(70, 145, 210)),
                    StrokeKind::Inside,
                );
                painter.galley(
                    tip_rect.min + Vec2::new(6.0, 4.0),
                    galley,
                    Color32::WHITE,
                );
            }
        }
    }

    fn draw_top_hud_and_gear_button(
        &mut self,
        ctx: &egui::Context,
        status: &DeviceStatus,
        peak_info: Option<(f64, f32)>,
    ) {
        let (ins_l, ins_t, ins_r, _ins_b) = crate::android_safe_insets_pts(ctx.pixels_per_point());

        // Compact read-only status strip on top-left
        egui::Area::new(Id::unique("top_left_hud"))
            .anchor(Align2::LEFT_TOP, Vec2::new(14.0 + ins_l, 9.0 + ins_t))
            .order(Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (dot_color, state_label) = if self.config.paused {
                        (Color32::from_rgb(230, 175, 55), "PAUSED")
                    } else if status.connected {
                        match self.config.source_mode {
                            SourceMode::PlutoSdrStock => {
                                (Color32::from_rgb(56, 214, 122), "PLUTO ONLINE")
                            }
                            SourceMode::PlutoSdrExtended => {
                                (Color32::from_rgb(56, 214, 122), "PLUTO EXT ONLINE")
                            }
                            _ => (Color32::from_rgb(56, 214, 122), "HACKRF ONLINE"),
                        }
                    } else if status.using_simulator {
                        (Color32::from_rgb(76, 175, 255), "DEMO SOURCE")
                    } else if self.config.source_mode.is_pluto() {
                        (Color32::from_rgb(235, 95, 95), "PLUTO WAIT")
                    } else {
                        (Color32::from_rgb(235, 95, 95), "USB WAIT")
                    };

                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::new(10.0, 18.0), Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 4.2, dot_color);

                    ui.label(
                        egui::RichText::new(state_label)
                            .monospace()
                            .size(11.5)
                            .color(dot_color),
                    );

                    ui.separator();

                    let band_str = if self.preset == BandPreset::Vtx58G {
                        let mut active_sys = Vec::new();
                        if self.overlay_opts.show_vtx_analog {
                            active_sys.push(self.overlay_opts.analog_table.short_label());
                        }
                        if self.overlay_opts.show_vtx_dji {
                            active_sys.push("DJI");
                        }
                        if self.overlay_opts.show_vtx_walksnail {
                            active_sys.push("WS");
                        }
                        if self.overlay_opts.show_wifi_5g {
                            active_sys.push("5G-WiFi");
                        }
                        let sys_tag = if active_sys.is_empty() {
                            String::from("NONE")
                        } else {
                            active_sys.join("+")
                        };
                        format!(
                            "{} [{}]  {:.1} - {:.1} MHz",
                            self.preset.short_name(),
                            sys_tag,
                            self.config.start_mhz,
                            self.config.stop_mhz
                        )
                    } else {
                        format!(
                            "{}  {:.1} - {:.1} MHz",
                            self.preset.short_name(),
                            self.config.start_mhz,
                            self.config.stop_mhz
                        )
                    };
                    ui.label(
                        egui::RichText::new(band_str)
                            .monospace()
                            .size(12.0)
                            .color(Color32::from_rgb(220, 232, 248)),
                    );

                    ui.separator();

                    let decay_tag = if self.show_decay {
                        format!(" | DECAY {:.1}s", self.decay_secs)
                    } else {
                        String::new()
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "RBW {:.1} kHz | {:.1} swp/s{}",
                            self.rbw_khz, status.sweeps_per_sec, decay_tag
                        ))
                        .monospace()
                        .size(11.0)
                        .color(Color32::from_rgb(145, 162, 185)),
                    );

                    if let Some((pk_f, pk_db)) = peak_info {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("PEAK {:.2} MHz ({:.1} dBFS)", pk_f, pk_db))
                                .monospace()
                                .size(11.5)
                                .color(Color32::from_rgb(250, 198, 76)),
                        );
                    }
                });
            });

        // Top-right corner Gear Icon Button (100% vector geometry, zero emojis)
        egui::Area::new(Id::unique("top_right_gear_btn"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-(14.0 + ins_r), 6.0 + ins_t))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                let btn_size = Vec2::new(32.0, 32.0);
                let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());

                if resp.clicked() {
                    self.settings_open = !self.settings_open;
                }

                let hovered = resp.hovered();
                let bg_color = if self.settings_open {
                    Color32::from_rgb(26, 72, 118)
                } else if hovered {
                    Color32::from_rgb(32, 42, 58)
                } else {
                    Color32::from_rgb(20, 26, 38)
                };

                let border_color = if self.settings_open {
                    Color32::from_rgb(88, 186, 255)
                } else if hovered {
                    Color32::from_rgb(110, 135, 168)
                } else {
                    Color32::from_rgb(52, 66, 86)
                };

                let icon_color = if self.settings_open {
                    Color32::from_rgb(215, 242, 255)
                } else if hovered {
                    Color32::from_rgb(230, 238, 248)
                } else {
                    Color32::from_rgb(172, 188, 208)
                };

                let painter = ui.painter();
                painter.rect(
                    rect,
                    CornerRadius::same(3),
                    bg_color,
                    Stroke::new(1.0, border_color),
                    StrokeKind::Inside,
                );

                paint_vector_gear(painter, rect.center(), icon_color, bg_color);

                resp.on_hover_text(if self.settings_open {
                    "설정 패널 닫기"
                } else {
                    "설정 패널 열기"
                });
            });
    }

    fn draw_settings_drawer(&mut self, ctx: &egui::Context, status: &DeviceStatus) {
        let (_ins_l, ins_t, ins_r, ins_b) = crate::android_safe_insets_pts(ctx.pixels_per_point());
        egui::Area::new(Id::unique("settings_drawer_panel"))
            .anchor(Align2::RIGHT_TOP, Vec2::new(-(14.0 + ins_r), 44.0 + ins_t))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let frame = egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(16, 21, 32, 246))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(62, 86, 118)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(14));

                frame.show(ui, |ui| {
                    ui.set_width(340.0);

                    // Header row
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("SWEEP & DISPLAY SETTINGS")
                                .strong()
                                .size(13.0)
                                .color(Color32::from_rgb(215, 232, 250)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("닫기").clicked() {
                                self.settings_open = false;
                            }
                        });
                    });

                    ui.separator();

                    let max_scroll_h =
                        (ctx.content_rect().height() - 108.0 - ins_t - ins_b).max(180.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_scroll_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                    // 1. Band Preset Select Box
                    ui.label(
                        egui::RichText::new("대역 프리셋 선택")
                            .size(12.0)
                            .color(Color32::from_rgb(168, 190, 215)),
                    );
                    let mut chosen_preset = self.preset;
                    egui::ComboBox::from_id_salt("band_preset_combo")
                        .width(310.0)
                        .selected_text(self.preset.label())
                        .show_ui(ui, |ui| {
                            for p in BandPreset::ALL {
                                ui.selectable_value(&mut chosen_preset, p, p.label());
                            }
                        });
                    if chosen_preset != self.preset {
                        self.select_preset(chosen_preset);
                    }

                    ui.add_space(6.0);

                    // 2. Start & Stop Frequency (1 MHz - 6000 MHz)
                    ui.label(
                        egui::RichText::new("주파수 범위 설정 (1 - 6000 MHz)")
                            .size(12.0)
                            .color(Color32::from_rgb(168, 190, 215)),
                    );

                    let mut enter_pressed = false;
                    ui.horizontal(|ui| {
                        ui.label("시작:");
                        let r1 = ui.add(
                            egui::DragValue::new(&mut self.input_start_mhz)
                                .range(MIN_FREQ_MHZ..=(self.input_stop_mhz - 1.0).max(MIN_FREQ_MHZ))
                                .speed(1.0)
                                .suffix(" MHz")
                                .max_decimals(1),
                        );
                        ui.label("끝:");
                        let r2 = ui.add(
                            egui::DragValue::new(&mut self.input_stop_mhz)
                                .range((self.input_start_mhz + 1.0).min(MAX_FREQ_MHZ)..=MAX_FREQ_MHZ)
                                .speed(1.0)
                                .suffix(" MHz")
                                .max_decimals(1),
                        );
                        if r1.lost_focus() || r2.lost_focus() || r1.drag_stopped() || r2.drag_stopped() {
                            enter_pressed = true;
                        }
                        if ui.button("적용").clicked() {
                            enter_pressed = true;
                        }
                    });

                    if enter_pressed {
                        if let Some((ps, pe)) = self.preset.default_range_mhz() {
                            if (self.input_start_mhz - ps).abs() > 0.5
                                || (self.input_stop_mhz - pe).abs() > 0.5
                            {
                                self.preset = BandPreset::Custom;
                            }
                        }
                        self.apply_frequency_range(self.input_start_mhz, self.input_stop_mhz);
                    }

                    ui.separator();

                    // 3. Universal Frequency Label Overlays (all toggleable independently in any mode)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("주파수 라벨 오버레이")
                                .size(12.0)
                                .color(Color32::from_rgb(168, 190, 215)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("전체 끄기").clicked() {
                                self.overlay_opts.set_all(false);
                            }
                            if ui.small_button("전체 켜기").clicked() {
                                self.overlay_opts.set_all(true);
                                self.show_channel_overlay = true;
                            }
                        });
                    });

                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_channel_overlay, "라벨 표시");
                        ui.checkbox(&mut self.show_channel_bandwidth, "대역폭 음영");
                    });

                    // 5.8G Analog VTX
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_vtx_analog,
                            egui::RichText::new("5.8G Analog")
                                .color(Color32::from_rgb(110, 210, 255)),
                        );
                        for tbl in VtxBandTable::ALL {
                            let selected = self.overlay_opts.analog_table == tbl;
                            if ui
                                .selectable_label(selected, tbl.short_label())
                                .on_hover_text(tbl.label())
                                .clicked()
                            {
                                self.overlay_opts.analog_table = tbl;
                                self.overlay_opts.show_vtx_analog = true;
                            }
                        }
                    });

                    // 5.8G DJI VTX
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_vtx_dji,
                            egui::RichText::new("5.8G DJI")
                                .color(Color32::from_rgb(255, 178, 82)),
                        );
                        egui::ComboBox::from_id_salt("dji_vtx_mode_combo")
                            .width(155.0)
                            .selected_text(self.overlay_opts.dji_mode.short_label())
                            .show_ui(ui, |ui| {
                                for m in DjiVtxMode::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.overlay_opts.dji_mode,
                                            m,
                                            m.short_label(),
                                        )
                                        .changed()
                                    {
                                        self.overlay_opts.show_vtx_dji = true;
                                    }
                                }
                            });
                    });

                    // 5.8G Walksnail VTX
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_vtx_walksnail,
                            egui::RichText::new("5.8G Walksnail")
                                .color(Color32::from_rgb(90, 236, 162)),
                        );
                        egui::ComboBox::from_id_salt("ws_vtx_mode_combo")
                            .width(135.0)
                            .selected_text(self.overlay_opts.walksnail_mode.short_label())
                            .show_ui(ui, |ui| {
                                for m in WalksnailMode::ALL {
                                    if ui
                                        .selectable_value(
                                            &mut self.overlay_opts.walksnail_mode,
                                            m,
                                            m.short_label(),
                                        )
                                        .changed()
                                    {
                                        self.overlay_opts.show_vtx_walksnail = true;
                                    }
                                }
                            });
                    });

                    // 1.2G/2.4G FPV VTX
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_vtx_12g,
                            egui::RichText::new("1.2G/2.4G VTX")
                                .color(Color32::from_rgb(138, 224, 255)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_wifi_5g,
                            egui::RichText::new("5G/6E Wi-Fi")
                                .color(Color32::from_rgb(190, 152, 255)),
                        );
                    });

                    // Wi-Fi 2.4G, BLE/UWB & GNSS
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_wifi_24g,
                            egui::RichText::new("2.4G Wi-Fi")
                                .color(Color32::from_rgb(90, 230, 238)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_ble_uwb,
                            egui::RichText::new("BLE/UWB")
                                .color(Color32::from_rgb(128, 178, 255)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_gnss,
                            egui::RichText::new("GNSS")
                                .color(Color32::from_rgb(248, 226, 98)),
                        );
                    });

                    // Aviation/Sat & License-Free/LoRa/ISM
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_aviation_sat,
                            egui::RichText::new("항공/해상/ADS-B/위성")
                                .color(Color32::from_rgb(255, 138, 118)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_license_free_ism,
                            egui::RichText::new("비면허/LoRa/ISM")
                                .color(Color32::from_rgb(255, 146, 182)),
                        );
                    });

                    // Licensed HAM/Commercial, Cellular 5G/LTE & Broadcast
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.overlay_opts.show_licensed_radio,
                            egui::RichText::new("HAM/업무/재난망")
                                .color(Color32::from_rgb(164, 238, 118)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_cellular,
                            egui::RichText::new("LTE/5G")
                                .color(Color32::from_rgb(255, 206, 128)),
                        );
                        ui.checkbox(
                            &mut self.overlay_opts.show_broadcast,
                            egui::RichText::new("방송")
                                .color(Color32::from_rgb(175, 205, 240)),
                        );
                    });

                    ui.separator();

                    // 3. Hardware & RF Gain Controls
                    ui.label(
                        egui::RichText::new("신호 소스 및 RF 게인")
                            .size(12.0)
                            .color(Color32::from_rgb(168, 190, 215)),
                    );

                    let mut cfg_changed = false;
                    let prev_source = self.config.source_mode;
                    egui::ComboBox::from_id_salt("source_mode_combo")
                        .width(305.0)
                        .selected_text(self.config.source_mode.label())
                        .show_ui(ui, |ui| {
                            for mode in SourceMode::ALL {
                                if ui
                                    .selectable_value(
                                        &mut self.config.source_mode,
                                        mode,
                                        mode.label(),
                                    )
                                    .changed()
                                {
                                    cfg_changed = true;
                                }
                            }
                        });

                    // When switching to Stock PlutoSDR (325M-3.8G), auto-adjust range if currently outside 325-3800 MHz
                    if self.config.source_mode != prev_source {
                        if self.config.source_mode == SourceMode::PlutoSdrStock
                            && (self.config.stop_mhz <= crate::pluto::PLUTO_STOCK_MIN_MHZ
                                || self.config.start_mhz >= crate::pluto::PLUTO_STOCK_MAX_MHZ)
                        {
                            self.preset = BandPreset::Wifi24G;
                            self.apply_frequency_range(2400.0, 2495.0);
                        } else if self.config.source_mode == SourceMode::PlutoSdrExtended
                            && self.config.stop_mhz <= crate::pluto::PLUTO_EXT_MIN_MHZ
                        {
                            self.apply_frequency_range(70.0, 108.0);
                        }
                    }

                    ui.label(
                        egui::RichText::new(format!(
                            "상태: {} | FW: {}",
                            status.status_text, status.firmware_version
                        ))
                        .monospace()
                        .size(10.5)
                        .color(Color32::from_rgb(135, 154, 178)),
                    );

                    ui.add_space(4.0);

                    if self.config.source_mode.is_pluto() {
                        ui.horizontal(|ui| {
                            ui.label("Pluto IP:");
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.pluto_host_input)
                                    .desired_width(145.0),
                            );
                            if (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                || ui.small_button("연결").clicked()
                            {
                                let trimmed = self.pluto_host_input.trim().to_string();
                                if !trimmed.is_empty() && trimmed != self.config.pluto_host {
                                    self.config.pluto_host = trimmed;
                                    cfg_changed = true;
                                }
                            }
                        });

                        ui.horizontal(|ui| {
                            ui.label("RX Gain:");
                            if ui
                                .add(
                                    egui::Slider::new(&mut self.config.pluto_gain_db, 0..=71)
                                        .suffix(" dB"),
                                )
                                .changed()
                            {
                                cfg_changed = true;
                            }
                        });

                        let range_hint = if self.config.source_mode == SourceMode::PlutoSdrExtended {
                            "지원 범위: 70 - 6000 MHz (AD9364 확장) | TCP 30431"
                        } else {
                            "지원 범위: 325 - 3800 MHz (기본 AD9363) | TCP 30431"
                        };
                        ui.label(
                            egui::RichText::new(range_hint)
                                .size(10.5)
                                .color(Color32::from_rgb(125, 150, 178)),
                        );
                    } else {
                        ui.horizontal(|ui| {
                            ui.label("LNA (IF):");
                            let mut lna = self.config.lna_gain_db as i32;
                            if ui
                                .add(egui::Slider::new(&mut lna, 0..=40).step_by(8.0).suffix(" dB"))
                                .changed()
                            {
                                self.config.lna_gain_db = (lna as u32) & !0x07;
                                cfg_changed = true;
                            }
                        });

                        ui.horizontal(|ui| {
                            ui.label("VGA (BB):");
                            let mut vga = self.config.vga_gain_db as i32;
                            if ui
                                .add(egui::Slider::new(&mut vga, 0..=62).step_by(2.0).suffix(" dB"))
                                .changed()
                            {
                                self.config.vga_gain_db = (vga as u32) & !0x01;
                                cfg_changed = true;
                            }
                        });

                        ui.horizontal(|ui| {
                            if ui
                                .checkbox(&mut self.config.rf_amp_enable, "RF Amp (+14 dB)")
                                .changed()
                            {
                                cfg_changed = true;
                            }
                            if ui
                                .checkbox(&mut self.config.bias_tee_enable, "Bias-T 전원")
                                .changed()
                            {
                                cfg_changed = true;
                            }
                        });
                    }

                    ui.separator();

                    // 4. FFT & Display Settings
                    ui.label(
                        egui::RichText::new("스펙트럼 / 워터폴 표시")
                            .size(12.0)
                            .color(Color32::from_rgb(168, 190, 215)),
                    );

                    ui.horizontal(|ui| {
                        ui.label("FFT 크기:");
                        egui::ComboBox::from_id_salt("fft_size_combo")
                            .selected_text(format!("{} pt", self.config.fft_size))
                            .show_ui(ui, |ui| {
                                for sz in [256usize, 512, 1024, 2048, 4096] {
                                    if ui
                                        .selectable_value(
                                            &mut self.config.fft_size,
                                            sz,
                                            format!(
                                                "{} pt ({:.1} kHz)",
                                                sz,
                                                20_000.0 / sz as f64
                                            ),
                                        )
                                        .changed()
                                    {
                                        cfg_changed = true;
                                    }
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_waterfall, "워터폴 표시");
                    });

                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_decay, "디케이(Decay)");
                        if self.show_decay {
                            ui.add(
                                egui::Slider::new(&mut self.decay_secs, 0.5..=30.0)
                                    .suffix(" 초")
                                    .max_decimals(1),
                            );
                        }
                        if ui.small_button("초기화").clicked() {
                            self.decay_bins_db = self.live_bins_db.clone();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_ema, "평균(EMA)");
                        if self.show_ema {
                            ui.add(
                                egui::Slider::new(&mut self.ema_alpha, 0.05..=0.80)
                                    .text("계수")
                                    .max_decimals(2),
                            );
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.show_peak_hold, "Peak Hold (무한)");
                        if ui.small_button("Peak 초기화").clicked() {
                            self.peak_bins_db = self.live_bins_db.clone();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("최소 dB:");
                        if ui
                            .add(
                                egui::Slider::new(&mut self.min_db, -115.0..=(self.max_db - 10.0))
                                    .suffix(" dB")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            self.waterfall.mark_dirty();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("최대 dB:");
                        if ui
                            .add(
                                egui::Slider::new(&mut self.max_db, (self.min_db + 10.0)..=5.0)
                                    .suffix(" dB")
                                    .max_decimals(0),
                            )
                            .changed()
                        {
                            self.waterfall.mark_dirty();
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label("색상표:");
                        egui::ComboBox::from_id_salt("palette_combo")
                            .width(210.0)
                            .selected_text(self.palette.label())
                            .show_ui(ui, |ui| {
                                for pal in ColorPalette::ALL {
                                    ui.selectable_value(&mut self.palette, pal, pal.label());
                                }
                            });
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let run_label = if self.config.paused {
                            "스윕 재개 (RUN)"
                        } else {
                            "일시정지 (PAUSE)"
                        };
                        if ui.button(run_label).clicked() {
                            self.config.paused = !self.config.paused;
                            cfg_changed = true;
                        }

                        if ui.button("워터폴 지우기").clicked() {
                            self.waterfall.clear();
                        }
                    });

                    if cfg_changed {
                        self.decay_bins_db.clear();
                        if self.show_peak_hold {
                            self.peak_bins_db.clear();
                        }
                        self.engine.update_config(self.config.clone());
                    }
                    });
                });
            });
    }
}

fn paint_vector_gear(painter: &Painter, center: Pos2, fg: Color32, bg: Color32) {
    let r_tooth = 9.4f32;
    let r_body = 6.8f32;
    let r_hole = 3.1f32;

    // 4 crossed tooth bars -> 8 symmetric radial gear teeth
    for i in 0..4 {
        let angle = (i as f32) * (PI / 4.0);
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [center - dir * r_tooth, center + dir * r_tooth],
            Stroke::new(3.3, fg),
        );
    }

    painter.circle_filled(center, r_body, fg);
    painter.circle_filled(center, r_hole, bg);
    painter.circle_stroke(center, r_hole + 0.6, Stroke::new(0.8, fg));
}

fn group_rgb(group: OverlayGroup) -> (u8, u8, u8) {
    match group {
        OverlayGroup::VtxAnalog => (88, 198, 255),
        OverlayGroup::VtxDji => (255, 166, 62),
        OverlayGroup::VtxWalksnail => (72, 232, 152),
        OverlayGroup::Vtx12G => (138, 224, 255),
        OverlayGroup::Wifi5G => (182, 138, 255),
        OverlayGroup::Wifi24G => (70, 224, 232),
        OverlayGroup::BluetoothBle => (120, 172, 255),
        OverlayGroup::Gnss => (245, 222, 82),
        OverlayGroup::AviationSat => (255, 132, 112),
        OverlayGroup::LicenseFreeIsm => (255, 138, 178),
        OverlayGroup::LicensedRadio => (158, 232, 112),
        OverlayGroup::Cellular => (255, 202, 118),
        OverlayGroup::Broadcast => (165, 198, 238),
    }
}
