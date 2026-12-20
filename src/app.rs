use crate::ascii::{convert_image, AsciiGrid, AsciiSettings, CharsetPreset, ColorMode, DitherMode};
use crate::renderer::AsciiRenderer;
use crate::theme::{self, ACCENT, ACCENT_HOVER, BG_BASE, BG_PANEL, BG_VOID, BORDER, BORDER_STRONG, STATUS_ERR, STATUS_OK, STATUS_WARN, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY};
use crate::video::{self, VideoExportFormat, VideoInfo, VideoStream};
use eframe::egui::{self, Align, Color32, ColorImage, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2};
use image::{DynamicImage, RgbImage};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompareMode {
    Ascii,
    Split,
    Source,
}

enum MediaSource {
    None,
    Image { path: PathBuf, img: DynamicImage },
    Video { info: VideoInfo },
}

enum ExportEvent {
    Done(PathBuf),
    Error(String),
}

struct Toast {
    text: String,
    color: Color32,
    until: Instant,
    reveal_path: Option<PathBuf>,
}

struct VideoPlayback {
    stop_flag: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<(f64, DynamicImage)>>>,
}

pub struct AsciiLabApp {
    settings: AsciiSettings,
    renderer: Option<AsciiRenderer>,
    renderer_err: Option<String>,
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,

    media: MediaSource,
    active_frame: Option<DynamicImage>,
    grid: Option<AsciiGrid>,
    ascii_tex: Option<TextureHandle>,
    source_tex: Option<TextureHandle>,
    dirty: bool,
    source_tex_dirty: bool,

    compare: CompareMode,
    split_ratio: f32,
    zoom: f32,
    pan: Vec2,

    // Kontrol video
    playing: bool,
    loop_video: bool,
    playhead: f64,
    playback: Option<VideoPlayback>,

    // Background export
    export_running: bool,
    export_label: String,
    export_done: Arc<AtomicUsize>,
    export_total: Arc<AtomicUsize>,
    export_cancel: Arc<AtomicBool>,
    export_rx: Option<mpsc::Receiver<ExportEvent>>,

    toast: Option<Toast>,
}

impl AsciiLabApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let (renderer, renderer_err) = match AsciiRenderer::new() {
            Ok(r) => (Some(r), None),
            Err(e) => (None, Some(e)),
        };

        Self {
            settings: AsciiSettings::default(),
            renderer,
            renderer_err,
            ffmpeg: video::find_binary("ffmpeg"),
            ffprobe: video::find_binary("ffprobe"),

            media: MediaSource::None,
            active_frame: None,
            grid: None,
            ascii_tex: None,
            source_tex: None,
            dirty: false,
            source_tex_dirty: false,

            compare: CompareMode::Ascii,
            split_ratio: 0.5,
            zoom: 1.0,
            pan: Vec2::ZERO,

            playing: false,
            loop_video: true,
            playhead: 0.0,
            playback: None,

            export_running: false,
            export_label: String::new(),
            export_done: Arc::new(AtomicUsize::new(0)),
            export_total: Arc::new(AtomicUsize::new(1)),
            export_cancel: Arc::new(AtomicBool::new(false)),
            export_rx: None,

            toast: None,
        }
    }

    fn downloads_dir() -> PathBuf {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let p = PathBuf::from(profile).join("Downloads");
            if p.exists() {
                return p;
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    fn current_stem(&self) -> String {
        let p = match &self.media {
            MediaSource::Image { path, .. } => Some(path.as_path()),
            MediaSource::Video { info } => Some(info.path.as_path()),
            MediaSource::None => None,
        };
        p.and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("asciilab")
            .to_owned()
    }

    fn set_toast(&mut self, text: impl Into<String>, color: Color32, reveal_path: Option<PathBuf>) {
        self.toast = Some(Toast {
            text: text.into(),
            color,
            until: Instant::now() + Duration::from_secs(5),
            reveal_path,
        });
    }

    fn is_video_ext(path: &Path) -> bool {
        matches!(
            path.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
            Some("mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "flv" | "wmv")
        )
    }

    fn open_file_dialog(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .add_filter(
                "Media (Image / Video)",
                &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tiff", "ico", "mp4", "mkv", "mov", "avi", "webm", "m4v"],
            )
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tiff", "ico"])
            .add_filter("Videos", &["mp4", "mkv", "mov", "avi", "webm", "m4v"])
            .pick_file();

        if let Some(path) = picked {
            self.load_path(path, ctx);
        }
    }

    fn load_path(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.stop_playback();
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;

        if Self::is_video_ext(&path) {
            let (Some(ffmpeg), Some(ffprobe)) = (self.ffmpeg.clone(), self.ffprobe.clone()) else {
                self.set_toast(
                    "FFmpeg belum terpasang. Jalankan: winget install Gyan.FFmpeg",
                    STATUS_ERR,
                    None,
                );
                return;
            };
            match video::probe_video(&ffprobe, &path) {
                Ok(info) => match video::extract_single_frame(&ffmpeg, &info, 0.0, 960) {
                    Ok(frame) => {
                        self.playhead = 0.0;
                        self.active_frame = Some(frame);
                        self.media = MediaSource::Video { info };
                        self.dirty = true;
                        self.source_tex_dirty = true;
                        ctx.request_repaint();
                    }
                    Err(e) => self.set_toast(e, STATUS_ERR, None),
                },
                Err(e) => self.set_toast(e, STATUS_ERR, None),
            }
        } else {
            match image::open(&path) {
                Ok(img) => {
                    self.active_frame = Some(img.clone());
                    self.media = MediaSource::Image { path, img };
                    self.dirty = true;
                    self.source_tex_dirty = true;
                    ctx.request_repaint();
                }
                Err(e) => self.set_toast(format!("Gagal membuka gambar: {e}"), STATUS_ERR, None),
            }
        }
    }

    fn stop_playback(&mut self) {
        if let Some(pb) = self.playback.take() {
            pb.stop_flag.store(true, Ordering::Relaxed);
        }
        self.playing = false;
    }

    fn start_playback(&mut self, ctx: &egui::Context) {
        let MediaSource::Video { info } = &self.media else {
            return;
        };
        let info = info.clone();
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            return;
        };
        let fps = self.settings.target_fps.clamp(5, 30);
        let loop_video = self.loop_video;
        let mut start_t = self.playhead;
        if start_t >= info.duration_secs - 0.1 {
            start_t = 0.0;
        }

        self.stop_playback();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let latest_frame = Arc::new(Mutex::new(None));
        let stop_bg = stop_flag.clone();
        let frame_bg = latest_frame.clone();
        let ctx_bg = ctx.clone();

        std::thread::spawn(move || {
            let frame_dur = Duration::from_secs_f64(1.0 / fps as f64);
            let mut cur_start = start_t;

            'outer: while !stop_bg.load(Ordering::Relaxed) {
                let Ok(mut stream) = VideoStream::start(&ffmpeg, &info, cur_start, fps, 640) else {
                    break;
                };
                let mut t = cur_start;
                while !stop_bg.load(Ordering::Relaxed) {
                    let tick = Instant::now();
                    let Some(frame) = stream.next_frame() else {
                        break;
                    };
                    if let Ok(mut guard) = frame_bg.lock() {
                        *guard = Some((t, frame));
                    }
                    ctx_bg.request_repaint();
                    t += 1.0 / fps as f64;
                    let elapsed = tick.elapsed();
                    if elapsed < frame_dur {
                        std::thread::sleep(frame_dur - elapsed);
                    }
                }
                if loop_video && !stop_bg.load(Ordering::Relaxed) {
                    cur_start = 0.0;
                } else {
                    break 'outer;
                }
            }
        });

        self.playing = true;
        self.playback = Some(VideoPlayback {
            stop_flag,
            latest_frame,
        });
    }

    fn seek_video(&mut self, t: f64, ctx: &egui::Context) {
        let MediaSource::Video { info } = &self.media else {
            return;
        };
        let info = info.clone();
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            return;
        };
        let was_playing = self.playing;
        self.stop_playback();
        let clamped = t.clamp(0.0, info.duration_secs.max(0.0));
        self.playhead = clamped;
        if let Ok(frame) = video::extract_single_frame(&ffmpeg, &info, clamped, 960) {
            self.active_frame = Some(frame);
            self.dirty = true;
            self.source_tex_dirty = true;
        }
        if was_playing {
            self.start_playback(ctx);
        }
    }

    fn rebuild_textures(&mut self, ctx: &egui::Context) {
        if self.source_tex_dirty {
            if let Some(frame) = &self.active_frame {
                let preview = if frame.width() > 1280 {
                    frame.resize(1280, 1280, image::imageops::FilterType::Triangle)
                } else {
                    frame.clone()
                };
                let rgb = preview.to_rgb8();
                let ci = ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw());
                match &mut self.source_tex {
                    Some(h) => h.set(ci, TextureOptions::LINEAR),
                    None => self.source_tex = Some(ctx.load_texture("source_tex", ci, TextureOptions::LINEAR)),
                }
            }
            self.source_tex_dirty = false;
        }

        if self.dirty {
            if let (Some(frame), Some(renderer)) = (&self.active_frame, &mut self.renderer) {
                let grid = convert_image(frame, &self.settings);
                let (w, h, rgb) = renderer.render_rgb(&grid, self.settings.font_size, self.settings.line_height, false);
                let ci = ColorImage::from_rgb([w, h], &rgb);
                match &mut self.ascii_tex {
                    Some(tex) => tex.set(ci, TextureOptions::LINEAR),
                    None => self.ascii_tex = Some(ctx.load_texture("ascii_tex", ci, TextureOptions::LINEAR)),
                }
                self.grid = Some(grid);
            }
            self.dirty = false;
        }
    }

    fn export_txt(&mut self) {
        let Some(grid) = &self.grid else { return };
        let path = Self::downloads_dir().join(format!("{}_ascii.txt", self.current_stem()));
        match std::fs::write(&path, grid.to_plain_text()) {
            Ok(()) => self.set_toast(format!("Disimpan: {}", path.display()), STATUS_OK, Some(path)),
            Err(e) => self.set_toast(format!("Gagal menyimpan TXT: {e}"), STATUS_ERR, None),
        }
    }

    fn export_html(&mut self) {
        let Some(grid) = &self.grid else { return };
        let stem = self.current_stem();
        let path = Self::downloads_dir().join(format!("{stem}_ascii.html"));
        match std::fs::write(&path, grid.to_html(&stem)) {
            Ok(()) => self.set_toast(format!("Disimpan: {}", path.display()), STATUS_OK, Some(path)),
            Err(e) => self.set_toast(format!("Gagal menyimpan HTML: {e}"), STATUS_ERR, None),
        }
    }

    fn export_png(&mut self) {
        let (Some(grid), Some(renderer)) = (&self.grid, &mut self.renderer) else { return };
        let (w, h, rgb) = renderer.render_rgb(grid, self.settings.font_size, self.settings.line_height, false);
        let Some(img) = RgbImage::from_raw(w as u32, h as u32, rgb) else {
            self.set_toast("Buffer gambar PNG tidak valid.", STATUS_ERR, None);
            return;
        };
        let path = Self::downloads_dir().join(format!("{}_ascii.png", self.current_stem()));
        match img.save(&path) {
            Ok(()) => self.set_toast(format!("Disimpan: {}", path.display()), STATUS_OK, Some(path)),
            Err(e) => self.set_toast(format!("Gagal menyimpan PNG: {e}"), STATUS_ERR, None),
        }
    }

    fn start_video_export(&mut self, format: VideoExportFormat, ctx: &egui::Context) {
        if self.export_running {
            return;
        }
        let MediaSource::Video { info } = &self.media else { return };
        let info = info.clone();
        let Some(ffmpeg) = self.ffmpeg.clone() else {
            self.set_toast("FFmpeg tidak ditemukan.", STATUS_ERR, None);
            return;
        };
        self.stop_playback();

        let ext = match format {
            VideoExportFormat::Mp4 => "mp4",
            VideoExportFormat::Gif => "gif",
        };
        let out_path = Self::downloads_dir().join(format!("{}_ascii.{ext}", self.current_stem()));
        let settings = self.settings.clone();
        let done = Arc::new(AtomicUsize::new(0));
        let total = Arc::new(AtomicUsize::new(1));
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();

        self.export_running = true;
        self.export_label = format!("Exporting .{ext}...");
        self.export_done = done.clone();
        self.export_total = total.clone();
        self.export_cancel = cancel.clone();
        self.export_rx = Some(rx);

        let ctx_bg = ctx.clone();
        let out_bg = out_path.clone();
        std::thread::spawn(move || {
            let res = video::export_video(&ffmpeg, &info, &settings, &out_bg, format, done, total, cancel);
            let _ = match res {
                Ok(()) => tx.send(ExportEvent::Done(out_bg)),
                Err(e) => tx.send(ExportEvent::Error(e)),
            };
            ctx_bg.request_repaint();
        });
    }

    fn poll_background(&mut self) {
        // Ambil frame terbaru dari streaming playback
        if let Some(pb) = &self.playback {
            if let Ok(mut guard) = pb.latest_frame.lock() {
                if let Some((t, frame)) = guard.take() {
                    self.playhead = t;
                    self.active_frame = Some(frame);
                    self.dirty = true;
                    self.source_tex_dirty = true;
                }
            }
        }

        // Ambil hasil background export
        let mut finished = None;
        if let Some(rx) = &self.export_rx {
            if let Ok(ev) = rx.try_recv() {
                finished = Some(ev);
            }
        }
        if let Some(ev) = finished {
            self.export_running = false;
            self.export_rx = None;
            match ev {
                ExportEvent::Done(p) => self.set_toast(format!("Ekspor selesai: {}", p.display()), STATUS_OK, Some(p)),
                ExportEvent::Error(e) => self.set_toast(e, STATUS_ERR, None),
            }
        }

        // Auto clear toast
        if let Some(t) = &self.toast {
            if Instant::now() > t.until {
                self.toast = None;
            }
        }
    }

    fn handle_drag_drop(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect()
        });
        if let Some(first) = dropped.into_iter().next() {
            if first.exists() {
                self.load_path(first, ctx);
            }
        }
    }

    fn color_rgb_picker(ui: &mut egui::Ui, label: &str, rgb: &mut [u8; 3]) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(12.0).color(TEXT_SECONDARY));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.color_edit_button_srgb(rgb).changed() {
                    changed = true;
                }
                ui.label(
                    RichText::new(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
                        .monospace()
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });
        changed
    }

    fn draw_top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("ASCIILAB").size(13.5).strong().color(TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.label(RichText::new("|").color(BORDER_STRONG));
            ui.add_space(4.0);

            if ui.button("Open File...").clicked() {
                self.open_file_dialog(&ctx);
            }

            let meta = match &self.media {
                MediaSource::None => "No media loaded".to_owned(),
                MediaSource::Image { path, img } => {
                    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("image");
                    format!("{name}  ·  {}×{}", img.width(), img.height())
                }
                MediaSource::Video { info } => {
                    let name = info.path.file_name().and_then(|s| s.to_str()).unwrap_or("video");
                    format!("{name}  ·  {}×{}  ·  {:.1}s", info.width, info.height, info.duration_secs)
                }
            };
            ui.label(RichText::new(meta).size(12.0).color(TEXT_SECONDARY));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                let has_media = !matches!(self.media, MediaSource::None);
                let is_video = matches!(self.media, MediaSource::Video { .. });

                if has_media && !self.export_running {
                    let label = if is_video { "Export .MP4" } else { "Export .PNG" };
                    if theme::primary_button(ui, label).clicked() {
                        if is_video {
                            self.start_video_export(VideoExportFormat::Mp4, &ctx);
                        } else {
                            self.export_png();
                        }
                    }
                    ui.add_space(4.0);
                    if !is_video && ui.button("Copy TXT").clicked() {
                        if let Some(grid) = &self.grid {
                            ctx.copy_text(grid.to_plain_text());
                            self.set_toast("Teks ASCII disalin ke clipboard.", STATUS_OK, None);
                        }
                    }
                } else if self.export_running {
                    if ui.button("Cancel").clicked() {
                        self.export_cancel.store(true, Ordering::Relaxed);
                    }
                }

                ui.add_space(8.0);
                if has_media {
                    for (mode, lbl) in [
                        (CompareMode::Source, "Source"),
                        (CompareMode::Split, "Split"),
                        (CompareMode::Ascii, "ASCII"),
                    ] {
                        if theme::chip_button(ui, lbl, self.compare == mode).clicked() {
                            self.compare = mode;
                        }
                    }
                }
            });
        });
    }

    fn draw_inspector(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical()
            .id_salt("inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut changed = false;

                // GRID & GEOMETRY
                theme::section_title(ui, "GRID & GEOMETRY");
                changed |= theme::slider_row_u32(ui, "Columns", &mut self.settings.cols, 24..=260, " ch");
                changed |= theme::slider_row(ui, "Char Aspect", &mut self.settings.char_aspect, 0.35..=0.85, 2, "");
                changed |= theme::slider_row(ui, "Glyph Size", &mut self.settings.font_size, 7.0..=24.0, 0, " px");
                changed |= theme::slider_row(ui, "Line Height", &mut self.settings.line_height, 0.90..=1.40, 2, "x");

                theme::divider(ui);

                // CHARACTER SET
                theme::section_title(ui, "CHARACTER SET");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for preset in CharsetPreset::ALL {
                        if theme::chip_button(ui, preset.label(), self.settings.preset == preset).clicked() {
                            self.settings.preset = preset;
                            if preset != CharsetPreset::Custom {
                                self.settings.custom_ramp = preset.chars().to_owned();
                            }
                            changed = true;
                        }
                    }
                });
                if self.settings.preset == CharsetPreset::Custom {
                    ui.add_space(4.0);
                    let resp = ui.add_sized(
                        [ui.available_width(), 24.0],
                        egui::TextEdit::singleline(&mut self.settings.custom_ramp).font(egui::FontId::monospace(12.0)),
                    );
                    if resp.changed() {
                        changed = true;
                    }
                }
                ui.add_space(4.0);
                if ui.checkbox(&mut self.settings.invert, "Invert luminance ramp").changed() {
                    changed = true;
                }

                theme::divider(ui);

                // TONE & DETAIL
                theme::section_title(ui, "TONE & DETAIL");
                changed |= theme::slider_row(ui, "Brightness", &mut self.settings.brightness, -0.6..=0.6, 2, "");
                changed |= theme::slider_row(ui, "Contrast", &mut self.settings.contrast, 0.3..=2.8, 2, "x");
                changed |= theme::slider_row(ui, "Gamma", &mut self.settings.gamma, 0.4..=2.4, 2, "");
                changed |= theme::slider_row(ui, "Edge Boost (Sobel)", &mut self.settings.edge_boost, 0.0..=1.0, 2, "");

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dither").size(12.0).color(TEXT_SECONDARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::chip_button(ui, "Bayer 4×4", self.settings.dither == DitherMode::Bayer4x4).clicked() {
                            self.settings.dither = DitherMode::Bayer4x4;
                            changed = true;
                        }
                        if theme::chip_button(ui, "None", self.settings.dither == DitherMode::None).clicked() {
                            self.settings.dither = DitherMode::None;
                            changed = true;
                        }
                    });
                });

                theme::divider(ui);

                // COLOR & CANVAS
                theme::section_title(ui, "COLOR & CANVAS");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for mode in ColorMode::ALL {
                        if theme::chip_button(ui, mode.label(), self.settings.color_mode == mode).clicked() {
                            self.settings.color_mode = mode;
                            changed = true;
                        }
                    }
                });
                ui.add_space(4.0);
                if self.settings.color_mode == ColorMode::Monochrome {
                    changed |= Self::color_rgb_picker(ui, "Glyph Color", &mut self.settings.fg_mono);
                } else if self.settings.color_mode == ColorMode::CustomTint {
                    changed |= Self::color_rgb_picker(ui, "Tint Color", &mut self.settings.custom_tint);
                }
                changed |= Self::color_rgb_picker(ui, "Background", &mut self.settings.bg_color);

                // VIDEO SECTION (muncul hanya jika video dimuat)
                if let MediaSource::Video { info } = &self.media {
                    let duration = info.duration_secs.max(0.1);
                    let has_audio = info.has_audio;
                    theme::divider(ui);
                    theme::section_title(ui, "VIDEO");

                    ui.horizontal(|ui| {
                        let play_lbl = if self.playing { "Pause" } else { "Play" };
                        if ui.button(play_lbl).clicked() {
                            if self.playing {
                                self.stop_playback();
                            } else {
                                self.start_playback(&ctx);
                            }
                        }
                        ui.checkbox(&mut self.loop_video, "Loop");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{:.1} / {:.1}s", self.playhead, duration))
                                    .monospace()
                                    .size(11.0)
                                    .color(TEXT_MUTED),
                            );
                        });
                    });

                    let mut t = self.playhead as f32;
                    let scrub = ui.add_sized(
                        [ui.available_width(), 18.0],
                        egui::Slider::new(&mut t, 0.0..=duration as f32).show_value(false),
                    );
                    if scrub.changed() && !scrub.drag_stopped() {
                        self.playhead = t as f64;
                    }
                    if scrub.drag_stopped() || scrub.clicked() {
                        self.seek_video(t as f64, &ctx);
                    }

                    theme::slider_row_u32(ui, "Target FPS", &mut self.settings.target_fps, 5..=30, " fps");
                    if has_audio {
                        ui.checkbox(&mut self.settings.include_audio, "Include original audio (.MP4)");
                    }
                }

                theme::divider(ui);

                // EXPORT ACTIONS
                theme::section_title(ui, "EXPORT  →  DOWNLOADS");
                let has_grid = self.grid.is_some();
                let is_video = matches!(self.media, MediaSource::Video { .. });

                ui.add_enabled_ui(has_grid && !self.export_running, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Save .PNG").clicked() {
                            self.export_png();
                        }
                        if ui.button("Save .TXT").clicked() {
                            self.export_txt();
                        }
                        if ui.button("Save .HTML").clicked() {
                            self.export_html();
                        }
                    });
                    if is_video {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if theme::primary_button(ui, "Export .MP4").clicked() {
                                self.start_video_export(VideoExportFormat::Mp4, &ctx);
                            }
                            if ui.button("Export .GIF").clicked() {
                                self.start_video_export(VideoExportFormat::Gif, &ctx);
                            }
                        });
                    }
                });

                if self.export_running {
                    ui.add_space(6.0);
                    let d = self.export_done.load(Ordering::Relaxed);
                    let tot = self.export_total.load(Ordering::Relaxed).max(1);
                    let frac = (d as f32 / tot as f32).clamp(0.0, 1.0);
                    ui.label(RichText::new(format!("{}  ({d}/{tot})", self.export_label)).size(11.5).color(ACCENT_HOVER));
                    ui.add(egui::ProgressBar::new(frac).fill(ACCENT));
                }

                if changed {
                    self.dirty = true;
                }
            });
    }

    fn draw_stage(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let avail = ui.available_rect_before_wrap();
        ui.painter().rect_filled(avail, CornerRadius::ZERO, BG_VOID);

        let is_drag_hover = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if matches!(self.media, MediaSource::None) {
            let box_size = Vec2::new(avail.width().min(480.0).max(260.0), 220.0);
            let box_rect = Rect::from_center_size(avail.center(), box_size);
            let stroke_col = if is_drag_hover { ACCENT } else { BORDER_STRONG };
            ui.painter().rect_filled(box_rect, CornerRadius::same(6), BG_BASE);
            ui.painter().rect_stroke(box_rect, CornerRadius::same(6), Stroke::new(1.0, stroke_col), StrokeKind::Inside);

            ui.scope_builder(egui::UiBuilder::new().max_rect(box_rect), |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(56.0);
                    ui.label(RichText::new("Drop image or video here").size(16.0).strong().color(TEXT_PRIMARY));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("PNG · JPG · WebP · BMP · GIF · MP4 · MKV · MOV · WebM")
                            .monospace()
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                    if let Some(err) = &self.renderer_err {
                        ui.add_space(8.0);
                        ui.label(RichText::new(err).size(11.5).color(STATUS_ERR));
                    }
                    ui.add_space(18.0);
                    if theme::primary_button(ui, "Browse File").clicked() {
                        self.open_file_dialog(&ctx);
                    }
                });
            });
            return;
        }

        // Interaksi zoom & pan di canvas
        let canvas_resp = ui.allocate_rect(avail, Sense::click_and_drag());
        if canvas_resp.hovered() {
            let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1 {
                let factor = (1.0 + scroll_y * 0.0025).clamp(0.8, 1.25);
                self.zoom = (self.zoom * factor).clamp(0.25, 5.0);
            }
        }
        if canvas_resp.double_clicked() {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }

        let Some(ascii_tex) = &self.ascii_tex else { return };
        let tex_size = ascii_tex.resolution_vec2();
        let pad = 28.0;
        let fit_w = (avail.width() - pad * 2.0).max(50.0) / tex_size.x.max(1.0);
        let fit_h = (avail.height() - pad * 2.0).max(50.0) / tex_size.y.max(1.0);
        let scale = fit_w.min(fit_h) * self.zoom;
        let draw_size = tex_size * scale;
        let draw_rect = Rect::from_center_size(avail.center() + self.pan, draw_size);

        // Interaksi drag: geser garis split jika di mode Split dan dekat garisnya
        let split_x = draw_rect.left() + draw_rect.width() * self.split_ratio;
        let dragging_split = if self.compare == CompareMode::Split && canvas_resp.dragged() {
            if let Some(pos) = canvas_resp.interact_pointer_pos() {
                (pos.x - split_x).abs() < 24.0
            } else {
                false
            }
        } else {
            false
        };

        if dragging_split {
            if let Some(pos) = canvas_resp.interact_pointer_pos() {
                self.split_ratio = ((pos.x - draw_rect.left()) / draw_rect.width().max(1.0)).clamp(0.02, 0.98);
            }
        } else if canvas_resp.dragged() {
            self.pan += canvas_resp.drag_delta();
        }

        let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let painter = ui.painter().with_clip_rect(avail);

        // Bingkai hairline tipis di sekeliling artwork
        painter.rect_stroke(draw_rect.expand(1.0), CornerRadius::ZERO, Stroke::new(1.0, BORDER), StrokeKind::Outside);

        match self.compare {
            CompareMode::Ascii => {
                painter.image(ascii_tex.id(), draw_rect, full_uv, Color32::WHITE);
            }
            CompareMode::Source => {
                if let Some(src) = &self.source_tex {
                    painter.image(src.id(), draw_rect, full_uv, Color32::WHITE);
                }
            }
            CompareMode::Split => {
                let sx = draw_rect.left() + draw_rect.width() * self.split_ratio;
                let left_clip = Rect::from_min_max(draw_rect.min, Pos2::new(sx, draw_rect.bottom())).intersect(avail);
                let right_clip = Rect::from_min_max(Pos2::new(sx, draw_rect.top()), draw_rect.max).intersect(avail);

                if let Some(src) = &self.source_tex {
                    painter.with_clip_rect(left_clip).image(src.id(), draw_rect, full_uv, Color32::WHITE);
                }
                painter.with_clip_rect(right_clip).image(ascii_tex.id(), draw_rect, full_uv, Color32::WHITE);

                // Garis pembanding & handle kecil
                painter.line_segment(
                    [Pos2::new(sx, draw_rect.top()), Pos2::new(sx, draw_rect.bottom())],
                    Stroke::new(1.5, ACCENT),
                );
                let knob = Rect::from_center_size(Pos2::new(sx, draw_rect.center().y), Vec2::new(10.0, 32.0));
                painter.rect_filled(knob, CornerRadius::same(3), BG_BASE);
                painter.rect_stroke(knob, CornerRadius::same(3), Stroke::new(1.0, ACCENT), StrokeKind::Inside);
            }
        }

        if is_drag_hover {
            painter.rect_stroke(avail.shrink(6.0), CornerRadius::same(6), Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
    }

    fn draw_status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(4.0);
            if let Some(g) = &self.grid {
                ui.label(
                    RichText::new(format!("{}×{} chars  ·  {} glyphs  ·  zoom {:.0}%", g.cols, g.rows, g.cols * g.rows, self.zoom * 100.0))
                        .monospace()
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            } else {
                ui.label(RichText::new("Ready").monospace().size(11.0).color(TEXT_MUTED));
            }

            ui.add_space(12.0);
            let (ff_col, ff_txt) = if self.ffmpeg.is_some() && self.ffprobe.is_some() {
                (STATUS_OK, "FFmpeg ready")
            } else {
                (STATUS_WARN, "Image only (FFmpeg missing)")
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.2, ff_col);
            ui.label(RichText::new(ff_txt).size(11.0).color(TEXT_SECONDARY));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                if let Some(toast) = &self.toast {
                    if let Some(path) = &toast.reveal_path {
                        if ui.small_button("Show in folder").clicked() {
                            #[cfg(target_os = "windows")]
                            {
                                let _ = std::process::Command::new("explorer")
                                    .arg(format!("/select,{}", path.display()))
                                    .spawn();
                            }
                        }
                    }
                    ui.label(RichText::new(&toast.text).size(11.5).color(toast.color));
                }
            });
        });
    }
}

impl eframe::App for AsciiLabApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_drag_drop(&ctx);
        self.poll_background();

        // Shortcut Space untuk Play/Pause video (jika tidak sedang mengetik di TextEdit)
        if !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Space))
            && matches!(self.media, MediaSource::Video { .. })
        {
            if self.playing {
                self.stop_playback();
            } else {
                self.start_playback(&ctx);
            }
        }

        self.rebuild_textures(&ctx);

        // Urutan panel eframe 0.38: top -> bottom -> left -> CentralPanel terakhir
        egui::Panel::top("top_bar")
            .resizable(false)
            .exact_size(44.0)
            .frame(
                Frame::default()
                    .fill(BG_BASE)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| self.draw_top_bar(ui));

        egui::Panel::bottom("status_bar")
            .resizable(false)
            .exact_size(26.0)
            .frame(
                Frame::default()
                    .fill(BG_BASE)
                    .inner_margin(Margin::symmetric(10, 2))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| self.draw_status_bar(ui));

        egui::Panel::left("inspector")
            .resizable(true)
            .default_size(292.0)
            .min_size(256.0)
            .max_size(380.0)
            .frame(
                Frame::default()
                    .fill(BG_PANEL)
                    .inner_margin(Margin::symmetric(14, 12))
                    .stroke(Stroke::new(1.0, BORDER)),
            )
            .show(ui, |ui| self.draw_inspector(ui));

        egui::CentralPanel::default()
            .frame(Frame::default().fill(BG_VOID))
            .show(ui, |ui| self.draw_stage(ui));

        if self.export_running {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }
}
