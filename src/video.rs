use crate::ascii::{convert_image, AsciiSettings};
use crate::renderer::AsciiRenderer;
use image::{DynamicImage, RgbImage};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn silent_cmd(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Cari ffmpeg/ffprobe di folder .exe dulu, lalu PATH sistem
pub fn find_binary(name: &str) -> Option<PathBuf> {
    let file_name = if cfg!(target_os = "windows") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let local = dir.join(&file_name);
            if local.exists() {
                return Some(local);
            }
        }
    }

    let check = silent_cmd(Path::new(&file_name))
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if matches!(check, Ok(s) if s.success()) {
        return Some(PathBuf::from(file_name));
    }
    None
}

#[derive(Clone, Debug)]
pub struct VideoInfo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_secs: f64,
    pub has_audio: bool,
}

fn parse_fps(raw: &str) -> f64 {
    let s = raw.trim();
    if let Some((n, d)) = s.split_once('/') {
        let num: f64 = n.parse().unwrap_or(24.0);
        let den: f64 = d.parse().unwrap_or(1.0);
        if den > 0.0 {
            return (num / den).clamp(1.0, 120.0);
        }
    }
    s.parse::<f64>().unwrap_or(24.0).clamp(1.0, 120.0)
}

pub fn probe_video(ffprobe: &Path, path: &Path) -> Result<VideoInfo, String> {
    let out = silent_cmd(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,r_frame_rate:format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Gagal menjalankan ffprobe: {e}"))?;

    if !out.status.success() {
        return Err("File video tidak dapat dibaca oleh ffprobe.".to_owned());
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() < 3 {
        return Err("Metadata video tidak lengkap.".to_owned());
    }

    let width: u32 = lines[0].parse().unwrap_or(0);
    let height: u32 = lines[1].parse().unwrap_or(0);
    let fps = parse_fps(lines[2]);
    let duration_secs = lines
        .get(3)
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
        .max(0.0);

    if width == 0 || height == 0 {
        return Err("Resolusi video tidak valid.".to_owned());
    }

    let audio_out = silent_cmd(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output();
    let has_audio = matches!(audio_out, Ok(o) if o.status.success() && !o.stdout.is_empty());

    Ok(VideoInfo {
        path: path.to_path_buf(),
        width,
        height,
        fps,
        duration_secs,
        has_audio,
    })
}

fn scaled_even_dims(src_w: u32, src_h: u32, max_w: u32) -> (u32, u32) {
    let w = src_w.min(max_w).max(2);
    let w = if w % 2 == 1 { w - 1 } else { w }.max(2);
    let h = ((src_h as f64 * w as f64 / src_w.max(1) as f64).round() as u32).max(2);
    let h = if h % 2 == 1 { h + 1 } else { h };
    (w, h)
}

pub fn extract_single_frame(
    ffmpeg: &Path,
    info: &VideoInfo,
    time_secs: f64,
    max_w: u32,
) -> Result<DynamicImage, String> {
    let (w, h) = scaled_even_dims(info.width, info.height, max_w);
    let ss = format!("{:.3}", time_secs.clamp(0.0, info.duration_secs.max(0.0)));
    let vf = format!("scale={w}:{h}");
    let out = silent_cmd(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-ss", &ss, "-i"])
        .arg(&info.path)
        .args(["-frames:v", "1", "-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .output()
        .map_err(|e| format!("Gagal menjalankan ffmpeg: {e}"))?;

    let expected = (w * h * 3) as usize;
    if !out.status.success() || out.stdout.len() < expected {
        return Err("Gagal mengambil frame video.".to_owned());
    }
    let rgb = RgbImage::from_raw(w, h, out.stdout[..expected].to_vec())
        .ok_or_else(|| "Buffer frame tidak valid.".to_owned())?;
    Ok(DynamicImage::ImageRgb8(rgb))
}

pub struct VideoStream {
    child: Child,
    stdout: BufReader<ChildStdout>,
    pub width: u32,
    pub height: u32,
    frame_buf: Vec<u8>,
}

impl VideoStream {
    pub fn start(
        ffmpeg: &Path,
        info: &VideoInfo,
        start_secs: f64,
        fps: u32,
        max_w: u32,
    ) -> Result<Self, String> {
        let (w, h) = scaled_even_dims(info.width, info.height, max_w);
        let ss = format!("{:.3}", start_secs.clamp(0.0, info.duration_secs.max(0.0)));
        let vf = format!("fps={},scale={w}:{h}", fps.clamp(1, 60));

        let mut child = silent_cmd(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-ss", &ss, "-i"])
            .arg(&info.path)
            .args(["-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("Gagal membuka stream ffmpeg: {e}"))?;

        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| "Stdout ffmpeg tidak tersedia.".to_owned())?,
        );

        Ok(Self {
            child,
            stdout,
            width: w,
            height: h,
            frame_buf: vec![0_u8; (w * h * 3) as usize],
        })
    }

    pub fn next_frame(&mut self) -> Option<DynamicImage> {
        self.stdout.read_exact(&mut self.frame_buf).ok()?;
        let img = RgbImage::from_raw(self.width, self.height, self.frame_buf.clone())?;
        Some(DynamicImage::ImageRgb8(img))
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum VideoExportFormat {
    Mp4,
    Gif,
}

pub fn export_video(
    ffmpeg: &Path,
    info: &VideoInfo,
    settings: &AsciiSettings,
    out_path: &Path,
    format: VideoExportFormat,
    progress_frames: Arc<AtomicUsize>,
    total_frames: Arc<AtomicUsize>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    let fps = settings.target_fps.clamp(5, 30);
    let est_total = (info.duration_secs * fps as f64).ceil().max(1.0) as usize;
    total_frames.store(est_total, Ordering::Relaxed);
    progress_frames.store(0, Ordering::Relaxed);

    // Hitung ukuran output genap untuk kompatibilitas libx264 yuv420p
    let (dec_w, dec_h) = scaled_even_dims(info.width, info.height, 960);
    let dummy = DynamicImage::new_rgb8(dec_w, dec_h);
    let sample_grid = convert_image(&dummy, settings);
    let mut renderer = AsciiRenderer::new()?;
    renderer.prepare(settings.font_size, settings.line_height);
    let (out_w, out_h) = renderer.output_dims(sample_grid.cols, sample_grid.rows, true);

    let mut decoder = VideoStream::start(ffmpeg, info, 0.0, fps, 960)?;

    let mut enc_cmd = silent_cmd(ffmpeg);
    enc_cmd
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
        ])
        .arg(format!("{out_w}x{out_h}"))
        .args(["-r", &fps.to_string(), "-i", "pipe:0"]);

    match format {
        VideoExportFormat::Mp4 => {
            if settings.include_audio && info.has_audio {
                enc_cmd.arg("-i").arg(&info.path);
                enc_cmd.args([
                    "-map", "0:v:0", "-map", "1:a:0?", "-c:a", "aac", "-b:a", "160k", "-shortest",
                ]);
            }
            enc_cmd.args([
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "20",
                "-preset",
                "fast",
                "-movflags",
                "+faststart",
            ]);
        }
        VideoExportFormat::Gif => {
            enc_cmd.args([
                "-vf",
                "split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer",
            ]);
        }
    }

    let mut encoder = enc_cmd
        .arg(out_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Gagal memulai encoder ffmpeg: {e}"))?;

    let mut stdin = encoder
        .stdin
        .take()
        .ok_or_else(|| "Stdin encoder ffmpeg tidak tersedia.".to_owned())?;

    let mut count = 0usize;
    let mut write_err: Option<String> = None;

    while let Some(frame) = decoder.next_frame() {
        if cancel.load(Ordering::Relaxed) {
            drop(stdin);
            let _ = encoder.kill();
            let _ = encoder.wait();
            let _ = std::fs::remove_file(out_path);
            return Err("Ekspor dibatalkan.".to_owned());
        }
        let grid = convert_image(&frame, settings);
        let (_, _, rgb) = renderer.render_rgb(&grid, settings.font_size, settings.line_height, true);
        if let Err(e) = stdin.write_all(&rgb) {
            write_err = Some(format!("Gagal menulis frame ke ffmpeg: {e}"));
            break;
        }
        count += 1;
        progress_frames.store(count, Ordering::Relaxed);
    }

    // Tutup stdin dulu supaya ffmpeg menulis header akhir (moov atom)
    drop(stdin);
    let status = encoder
        .wait()
        .map_err(|e| format!("Error menunggu ffmpeg selesai: {e}"))?;

    if let Some(err) = write_err {
        return Err(err);
    }
    if !status.success() {
        return Err("FFmpeg gagal mengekspor video. Periksa codec atau lokasi file.".to_owned());
    }
    Ok(())
}
