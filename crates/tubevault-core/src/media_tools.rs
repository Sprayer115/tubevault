use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;

use crate::error::{CoreError, CoreResult};
use crate::models::{BinaryHealth, Chapter, Settings};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaProbe {
    pub duration_sec: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub file_size_bytes: u64,
    pub chapters: Vec<Chapter>,
}

#[derive(Debug, Deserialize)]
struct ProbeOutput {
    #[serde(default)]
    streams: Vec<ProbeStream>,
    #[serde(default)]
    format: ProbeFormat,
    #[serde(default)]
    chapters: Vec<ProbeChapter>,
}

#[derive(Debug, Deserialize)]
struct ProbeChapter {
    start_time: Option<String>,
    end_time: Option<String>,
    #[serde(default)]
    tags: ProbeChapterTags,
}

#[derive(Debug, Default, Deserialize)]
struct ProbeChapterTags {
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProbeStream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    duration: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ProbeFormat {
    duration: Option<String>,
    size: Option<String>,
}

fn binary_version(path: &str, version_arg: &str) -> Option<String> {
    let output = Command::new(path)
        .env("PATH", augmented_tool_path(&[path]))
        .arg(version_arg)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    stdout
        .lines()
        .chain(stderr.lines())
        .find(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
}

pub fn check_binaries(settings: &Settings) -> BinaryHealth {
    let ytdlp_version = binary_version(&settings.ytdlp_path, "--version");
    let ffmpeg_version = binary_version(&settings.ffmpeg_path, "-version");
    let ffprobe_version = binary_version(&settings.ffprobe_path, "-version");
    BinaryHealth {
        ytdlp_ok: ytdlp_version.is_some(),
        ytdlp_version,
        ytdlp_path: settings.ytdlp_path.clone(),
        ffmpeg_ok: ffmpeg_version.is_some(),
        ffmpeg_version,
        ffmpeg_path: settings.ffmpeg_path.clone(),
        ffprobe_ok: ffprobe_version.is_some(),
        ffprobe_path: settings.ffprobe_path.clone(),
    }
}

fn parse_fraction(value: Option<&str>) -> Option<f64> {
    let value = value?.trim();
    if value.is_empty() || value == "0/0" || value == "N/A" {
        return None;
    }
    if let Some((numerator, denominator)) = value.split_once('/') {
        let numerator = numerator.parse::<f64>().ok()?;
        let denominator = denominator.parse::<f64>().ok()?;
        (denominator != 0.0).then_some(numerator / denominator)
    } else {
        value.parse().ok()
    }
    .filter(|fps| fps.is_finite() && *fps > 0.0)
}

pub fn probe_media(ffprobe_path: &str, file_path: &Path) -> CoreResult<MediaProbe> {
    if !file_path.is_file() {
        return Err(CoreError::NotFound(file_path.display().to_string()));
    }
    let output = Command::new(ffprobe_path)
        .env("PATH", augmented_tool_path(&[ffprobe_path]))
        .args([
            "-v",
            "error",
            "-show_chapters",
            "-show_entries",
            "format=duration,size:stream=codec_type,codec_name,width,height,avg_frame_rate,r_frame_rate,duration",
            "-of",
            "json",
            "--",
        ])
        .arg(file_path)
        .output()?;
    if !output.status.success() {
        return Err(CoreError::ExternalTool(format!(
            "ffprobe: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let probe: ProbeOutput = serde_json::from_slice(&output.stdout)?;
    let video = probe
        .streams
        .iter()
        .find(|stream| stream.codec_type.as_deref() == Some("video"));
    let audio = probe
        .streams
        .iter()
        .find(|stream| stream.codec_type.as_deref() == Some("audio"));
    let duration_sec = probe
        .format
        .duration
        .as_deref()
        .and_then(|duration| duration.parse::<f64>().ok())
        .or_else(|| {
            probe
                .streams
                .iter()
                .filter_map(|stream| stream.duration.as_deref()?.parse::<f64>().ok())
                .reduce(f64::max)
        })
        .filter(|duration| duration.is_finite() && *duration >= 0.0)
        .unwrap_or(0.0);
    let file_size_bytes = probe
        .format
        .size
        .as_deref()
        .and_then(|size| size.parse::<u64>().ok())
        .unwrap_or(std::fs::metadata(file_path)?.len());
    let chapters = probe
        .chapters
        .into_iter()
        .filter_map(|chapter| {
            let start_sec = chapter.start_time?.parse::<f64>().ok()?;
            let end_sec = chapter.end_time?.parse::<f64>().ok()?;
            (start_sec.is_finite() && end_sec.is_finite()).then(|| Chapter {
                title: chapter
                    .tags
                    .title
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| "Kapitel".into()),
                start_sec,
                end_sec,
            })
        })
        .collect();
    Ok(MediaProbe {
        duration_sec,
        width: video.and_then(|stream| stream.width),
        height: video.and_then(|stream| stream.height),
        fps: video.and_then(|stream| {
            parse_fraction(stream.avg_frame_rate.as_deref())
                .or_else(|| parse_fraction(stream.r_frame_rate.as_deref()))
        }),
        video_codec: video.and_then(|stream| stream.codec_name.clone()),
        audio_codec: audio.and_then(|stream| stream.codec_name.clone()),
        file_size_bytes,
        chapters,
    })
}

fn run_thumbnail_command(ffmpeg_path: &str, media_path: &Path, out_jpg: &Path, seek: &str) -> CoreResult<()> {
    let output = Command::new(ffmpeg_path)
        .env("PATH", augmented_tool_path(&[ffmpeg_path]))
        .args(["-y", "-ss", seek, "-i"])
        .arg(media_path)
        .args(["-vframes", "1", "-q:v", "3"])
        .arg(out_jpg)
        .output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(CoreError::ExternalTool(format!(
            "ffmpeg Thumbnail: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

pub fn generate_frame_thumbnail(
    ffmpeg_path: &str,
    media_path: &Path,
    out_jpg: &Path,
) -> CoreResult<()> {
    if let Some(parent) = out_jpg.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match run_thumbnail_command(ffmpeg_path, media_path, out_jpg, "00:00:03") {
        Ok(()) => Ok(()),
        Err(first_error) => run_thumbnail_command(ffmpeg_path, media_path, out_jpg, "00:00:00")
            .map_err(|_| first_error),
    }
}

/// What has to happen to a file before the WKWebView `<video>` element can play it (ADR-0004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionPlan {
    /// Plays as is.
    None,
    /// Video stream is playable, only the container or the audio codec is not: copy video, fix the rest (seconds).
    Remux { copy_audio: bool },
    /// Video codec is not playable (e.g. AV1 without hardware decoder): full re-encode (slow).
    Transcode,
}

fn normalized_codec(codec: Option<&str>) -> Option<String> {
    codec
        .map(|codec| codec.to_ascii_lowercase())
        .filter(|codec| codec != "none" && !codec.is_empty())
}

pub fn wkwebview_conversion_plan(
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
    ext: &str,
) -> ConversionPlan {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let video = normalized_codec(video_codec);
    let audio = normalized_codec(audio_codec);

    let Some(video) = video else {
        // Audio only.
        let ok = match ext.as_str() {
            "mp3" | "wav" => true,
            "m4a" => matches!(audio.as_deref(), None | Some("aac" | "mp4a" | "mp3")),
            _ => false,
        };
        return if ok { ConversionPlan::None } else { ConversionPlan::Transcode };
    };

    let is_h264_or_hevc = matches!(video.as_str(), "h264" | "hevc" | "h265")
        || video.starts_with("avc1")
        || video.starts_with("hvc1")
        || video.starts_with("hev1");
    let is_vp9 = video == "vp9" || video.starts_with("vp09");
    if !is_h264_or_hevc && !is_vp9 {
        return ConversionPlan::Transcode;
    }

    let audio_copyable = audio
        .as_deref()
        .is_none_or(|codec| matches!(codec, "aac" | "mp3" | "alac") || codec.starts_with("mp4a"));
    // VP9 is only accepted in MP4 (tested in WKWebView); H.264/HEVC also in m4v/mov.
    let container_ok = match ext.as_str() {
        "mp4" => true,
        "m4v" | "mov" => is_h264_or_hevc,
        _ => false,
    };
    if container_ok && audio_copyable {
        ConversionPlan::None
    } else {
        ConversionPlan::Remux { copy_audio: audio_copyable }
    }
}

/// True when the file needs the slow full re-encode.
pub fn needs_wkwebview_transcode(
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
    ext: &str,
) -> bool {
    wkwebview_conversion_plan(video_codec, audio_codec, ext) == ConversionPlan::Transcode
}

/// Runs a prepared ffmpeg command with `-progress pipe:1` and reports percentages.
/// Returns ffmpeg's stderr as the error text.
fn run_ffmpeg_with_progress(
    command: &mut Command,
    duration_sec: Option<f64>,
    on_progress: &(dyn Fn(f64) + Send + Sync),
) -> Result<(), String> {
    command
        .args(["-progress", "pipe:1", "-nostats"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    on_progress(0.0);
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    // stderr must be drained concurrently, otherwise ffmpeg can block on a full pipe.
    let stderr_reader = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = stderr.read_to_string(&mut buf);
            buf
        })
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(pct) = duration_sec.and_then(|d| parse_progress_pct(&line, d)) {
                on_progress(pct);
            }
        }
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    let stderr_text = stderr_reader
        .and_then(|handle| handle.join().ok())
        .unwrap_or_default();
    if status.success() {
        on_progress(100.0);
        Ok(())
    } else {
        Err(stderr_text.trim().to_string())
    }
}

/// Copies the video stream into an MP4 and only converts what WKWebView cannot play (seconds, no quality loss).
pub fn remux_to_wkwebview_mp4_with_progress(
    ffmpeg_path: &str,
    input: &Path,
    output: &Path,
    copy_audio: bool,
    video_codec: Option<&str>,
    duration_sec: Option<f64>,
    on_progress: &(dyn Fn(f64) + Send + Sync),
) -> CoreResult<()> {
    if input == output {
        return Err(CoreError::InvalidInput(
            "Ziel muss sich vom Ausgangspfad unterscheiden".into(),
        ));
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut command = Command::new(ffmpeg_path);
    command
        .env("PATH", augmented_tool_path(&[ffmpeg_path]))
        .arg("-y")
        .arg("-i")
        .arg(input)
        // Only the first video and audio stream: MP4 cannot hold WebM subtitles or data streams.
        .args(["-map", "0:v:0", "-map", "0:a:0?", "-c:v", "copy"]);
    let hevc = video_codec
        .map(str::to_ascii_lowercase)
        .is_some_and(|codec| codec.contains("hevc") || codec.contains("h265") || codec.starts_with("hvc1") || codec.starts_with("hev1"));
    if hevc {
        command.args(["-tag:v", "hvc1"]);
    }
    if copy_audio {
        command.args(["-c:a", "copy"]);
    } else {
        command.args(["-c:a", "aac", "-b:a", "192k"]);
    }
    command.args(["-movflags", "+faststart"]).arg(output);
    run_ffmpeg_with_progress(&mut command, duration_sec, on_progress)
        .map_err(|error| CoreError::ExternalTool(format!("Umverpacken fehlgeschlagen: {error}")))
}

/// Converts according to `plan`. `Transcode` (and `None`, when the user asked for an explicit optimisation)
/// re-encode with VideoToolbox.
#[allow(clippy::too_many_arguments)]
pub fn convert_to_wkwebview_mp4(
    ffmpeg_path: &str,
    input: &Path,
    output: &Path,
    plan: ConversionPlan,
    video_codec: Option<&str>,
    is_4k_or_hdr: bool,
    duration_sec: Option<f64>,
    on_progress: &(dyn Fn(f64) + Send + Sync),
) -> CoreResult<()> {
    match plan {
        ConversionPlan::Remux { copy_audio } => remux_to_wkwebview_mp4_with_progress(
            ffmpeg_path, input, output, copy_audio, video_codec, duration_sec, on_progress,
        ),
        ConversionPlan::Transcode | ConversionPlan::None => transcode_to_wkwebview_mp4_with_progress(
            ffmpeg_path, input, output, is_4k_or_hdr, duration_sec, on_progress,
        ),
    }
}

pub fn transcode_to_wkwebview_mp4(
    ffmpeg_path: &str,
    input: &Path,
    output: &Path,
    is_4k_or_hdr: bool,
) -> CoreResult<()> {
    transcode_to_wkwebview_mp4_with_progress(ffmpeg_path, input, output, is_4k_or_hdr, None, &|_| {})
}

/// Parses one `-progress` line (`out_time_us=123`) into a percentage of `duration_sec`.
pub(crate) fn parse_progress_pct(line: &str, duration_sec: f64) -> Option<f64> {
    let value = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms="))?;
    let micros: f64 = value.trim().parse().ok()?;
    if duration_sec <= 0.0 || micros < 0.0 {
        return None;
    }
    Some((micros / 1_000_000.0 / duration_sec * 100.0).clamp(0.0, 99.0))
}

pub fn transcode_to_wkwebview_mp4_with_progress(
    ffmpeg_path: &str,
    input: &Path,
    output: &Path,
    is_4k_or_hdr: bool,
    duration_sec: Option<f64>,
    on_progress: &(dyn Fn(f64) + Send + Sync),
) -> CoreResult<()> {
    if input == output {
        return Err(CoreError::InvalidInput(
            "Transcoding-Ziel muss sich vom Ausgangspfad unterscheiden".into(),
        ));
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let attempts = [
        ("hevc_videotoolbox", true),
        ("h264_videotoolbox", false),
        ("libx264", false),
    ];
    let mut errors = Vec::new();
    for (encoder, hevc) in attempts {
        let mut command = Command::new(ffmpeg_path);
        command
            .env("PATH", augmented_tool_path(&[ffmpeg_path]))
            .arg("-y")
            .arg("-i")
            .arg(input)
            .args(["-c:v", encoder]);
        if hevc {
            command.args(["-tag:v", "hvc1"]);
        }
        if encoder == "libx264" {
            command.args(["-preset", "medium", "-crf", "20"]);
        } else if is_4k_or_hdr {
            command.args(["-b:v", "8M"]);
        } else {
            command.args(["-q:v", "60"]);
        }
        command.args(["-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart"]);
        command.arg(output);
        match run_ffmpeg_with_progress(&mut command, duration_sec, on_progress) {
            Ok(()) => return Ok(()),
            Err(error) => errors.push(format!("{}: {}", encoder, error)),
        }
    }
    Err(CoreError::ExternalTool(format!(
        "Transcoding fehlgeschlagen ({})",
        errors.join(" | ")
    )))
}

fn is_blocked_thumbnail_host(url: &url::Url) -> bool {
    let Some(host) = url.host_str() else {
        return true;
    };
    let lower = host.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00 == 0xfc00)
                    || (v6.segments()[0] & 0xffc0 == 0xfe80)
            }
        };
    }
    false
}

pub async fn download_thumbnail(url: &str, destination: &Path) -> CoreResult<()> {
    const MAX_THUMBNAIL_BYTES: usize = 10 * 1024 * 1024;
    let parsed = url::Url::parse(url).map_err(|error| CoreError::InvalidInput(error.to_string()))?;
    if !matches!(parsed.scheme(), "http" | "https") || is_blocked_thumbnail_host(&parsed) {
        return Err(CoreError::InvalidInput(
            "Nur öffentliche HTTP(S)-Thumbnails werden unterstützt".into(),
        ));
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| CoreError::Network(error.to_string()))?;
    let mut response = client
        .get(parsed)
        .send()
        .await
        .map_err(|error| CoreError::Network(error.to_string()))?;
    if !response.status().is_success() {
        return Err(CoreError::Network(format!(
            "Thumbnail HTTP {}",
            response.status()
        )));
    }
    if let Some(len) = response.content_length() {
        if len as usize > MAX_THUMBNAIL_BYTES {
            return Err(CoreError::InvalidInput("Thumbnail ist größer als 10 MB".into()));
        }
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| CoreError::Network(error.to_string()))?
    {
        if bytes.len().saturating_add(chunk.len()) > MAX_THUMBNAIL_BYTES {
            return Err(CoreError::InvalidInput("Thumbnail ist größer als 10 MB".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let temporary = destination.with_extension("download");
    tokio::fs::write(&temporary, bytes).await?;
    tokio::fs::rename(&temporary, destination).await?;
    Ok(())
}

pub(crate) fn binary_fallback(homebrew_path: &str, name: &str) -> String {
    if PathBuf::from(homebrew_path).is_file() {
        homebrew_path.to_string()
    } else {
        name.to_string()
    }
}

/// Builds a `PATH` suitable for macOS GUI launches (where `launchd` only sets `/usr/bin:/bin:/usr/sbin:/sbin`)
/// so external tools like `yt-dlp` can discover `deno`, `node`, `ffmpeg`, etc.
pub(crate) fn augmented_tool_path(extra_tool_paths: &[&str]) -> OsString {
    augmented_tool_path_from(
        std::env::var_os("PATH").as_deref(),
        dirs::home_dir().as_deref(),
        extra_tool_paths,
    )
}

pub(crate) fn augmented_tool_path_from(
    current_path: Option<&OsStr>,
    home: Option<&Path>,
    extra_tool_paths: &[&str],
) -> OsString {
    let mut dirs_list: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    let mut push_unique = |dir: PathBuf| {
        if !dir.as_os_str().is_empty() && seen.insert(dir.clone()) {
            dirs_list.push(dir);
        }
    };

    if let Some(current) = current_path {
        for dir in std::env::split_paths(current) {
            push_unique(dir);
        }
    }

    for tool_path in extra_tool_paths {
        if let Some(parent) = Path::new(tool_path).parent() {
            if !parent.as_os_str().is_empty() {
                push_unique(parent.to_path_buf());
            }
        }
    }

    for standard in [
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/usr/local/bin",
        "/usr/local/sbin",
    ] {
        push_unique(PathBuf::from(standard));
    }

    if let Some(home) = home {
        for user_bin in [".deno/bin", ".bun/bin", ".local/bin", ".cargo/bin"] {
            push_unique(home.join(user_bin));
        }
    }

    let valid_dirs: Vec<PathBuf> = dirs_list
        .into_iter()
        .filter(|dir| {
            let valid = std::env::join_paths([dir]).is_ok();
            if !valid {
                tracing::warn!(dir = %dir.display(), "Ungültiger PATH-Eintrag wird übersprungen");
            }
            valid
        })
        .collect();

    std::env::join_paths(valid_dirs).unwrap_or_else(|error| {
        tracing::warn!(%error, "Erweiterter PATH konnte nicht zusammengebaut werden");
        current_path.unwrap_or_default().to_os_string()
    })
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub(crate) fn find_in_path(binary: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path)
        .map(|dir| dir.join(binary))
        .find(|candidate| is_executable_file(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_webview_formats_do_not_need_transcoding() {
        assert!(!needs_wkwebview_transcode(Some("h264"), Some("aac"), "mp4"));
        assert!(!needs_wkwebview_transcode(Some("avc1"), Some("mp4a"), "m4v"));
        assert!(!needs_wkwebview_transcode(Some("hevc"), Some("aac"), "mov"));
        assert!(!needs_wkwebview_transcode(None, Some("aac"), "m4a"));
        assert!(!needs_wkwebview_transcode(None, Some("mp3"), "mp3"));
        assert!(!needs_wkwebview_transcode(None, None, "wav"));
    }

    #[test]
    fn parses_ffmpeg_progress_lines() {
        assert_eq!(parse_progress_pct("out_time_us=30000000", 60.0), Some(50.0));
        assert_eq!(parse_progress_pct("out_time_us=90000000", 60.0), Some(99.0));
        assert_eq!(parse_progress_pct("frame=12", 60.0), None);
        assert_eq!(parse_progress_pct("out_time_us=N/A", 60.0), None);
        assert_eq!(parse_progress_pct("out_time_us=1000", 0.0), None);
    }

    #[test]
    fn av1_and_unknown_video_codecs_need_a_full_transcode() {
        for codec in ["av1", "av01", "av01.0.12M.08", "vp8", "theora"] {
            assert!(needs_wkwebview_transcode(Some(codec), Some("aac"), "mp4"), "{codec}");
        }
    }

    #[test]
    fn vp9_in_mp4_with_aac_plays_natively() {
        // ADR-0004: verified in a real WKWebView on Apple Silicon.
        for codec in ["vp9", "vp09.00.50.08"] {
            assert_eq!(wkwebview_conversion_plan(Some(codec), Some("aac"), "mp4"), ConversionPlan::None);
            assert_eq!(wkwebview_conversion_plan(Some(codec), Some("mp4a.40.2"), ".mp4"), ConversionPlan::None);
        }
        for codec in ["h264", "avc1.640028", "hevc", "hvc1.1.6.L153"] {
            assert_eq!(wkwebview_conversion_plan(Some(codec), Some("aac"), "mp4"), ConversionPlan::None);
        }
    }

    #[test]
    fn wrong_container_or_audio_is_only_remuxed() {
        use ConversionPlan::Remux;
        // WebM/MKV container with a playable video codec: copy the video.
        assert_eq!(wkwebview_conversion_plan(Some("vp9"), Some("opus"), "webm"), Remux { copy_audio: false });
        assert_eq!(wkwebview_conversion_plan(Some("h264"), Some("aac"), "mkv"), Remux { copy_audio: true });
        assert_eq!(wkwebview_conversion_plan(Some("h264"), Some("vorbis"), "mkv"), Remux { copy_audio: false });
        // Opus/Vorbis audio in an MP4 is converted to AAC, video untouched.
        assert_eq!(wkwebview_conversion_plan(Some("h264"), Some("opus"), "mp4"), Remux { copy_audio: false });
        // VP9 is only trusted in MP4, not in MOV.
        assert_eq!(wkwebview_conversion_plan(Some("vp9"), Some("aac"), "mov"), Remux { copy_audio: true });
        assert!(!needs_wkwebview_transcode(Some("vp9"), Some("opus"), "webm"));
    }

    #[test]
    fn remux_keeps_the_vp9_stream_and_converts_opus_to_aac() {
        let ffmpeg = "ffmpeg";
        if Command::new(ffmpeg).arg("-version").output().is_err() {
            return; // ffmpeg not installed in this environment
        }
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("in.webm");
        let output = dir.path().join("out.mp4");
        let made = Command::new(ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25:duration=1", "-f", "lavfi", "-i", "sine=duration=1", "-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-c:a", "libopus"])
            .arg(&input)
            .status();
        if !matches!(made, Ok(status) if status.success()) {
            return; // no libvpx-vp9/libopus in this ffmpeg build
        }
        let seen = std::sync::Mutex::new(Vec::new());
        let plan = wkwebview_conversion_plan(Some("vp9"), Some("opus"), "webm");
        assert_eq!(plan, ConversionPlan::Remux { copy_audio: false });
        convert_to_wkwebview_mp4(ffmpeg, &input, &output, plan, Some("vp9"), false, Some(1.0), &|pct| seen.lock().unwrap().push(pct)).unwrap();
        let probe = probe_media("ffprobe", &output).unwrap();
        assert_eq!(probe.video_codec.as_deref(), Some("vp9"));
        assert_eq!(probe.audio_codec.as_deref(), Some("aac"));
        assert_eq!(seen.lock().unwrap().last().copied(), Some(100.0));
        assert_eq!(wkwebview_conversion_plan(probe.video_codec.as_deref(), probe.audio_codec.as_deref(), "mp4"), ConversionPlan::None);
    }

    #[test]
    fn audio_only_files_follow_container_rules() {
        assert_eq!(wkwebview_conversion_plan(None, Some("aac"), "m4a"), ConversionPlan::None);
        assert_eq!(wkwebview_conversion_plan(Some("none"), Some("mp3"), "mp3"), ConversionPlan::None);
        assert_eq!(wkwebview_conversion_plan(None, Some("opus"), "m4a"), ConversionPlan::Transcode);
        assert_eq!(wkwebview_conversion_plan(None, Some("opus"), "opus"), ConversionPlan::Transcode);
    }

    #[test]
    fn parses_frame_rate_fractions() {
        assert_eq!(parse_fraction(Some("30000/1001")), Some(29.97002997002997));
        assert_eq!(parse_fraction(Some("0/0")), None);
        assert_eq!(parse_fraction(Some("25")), Some(25.0));
    }

    #[test]
    fn augments_macos_gui_path_and_deduplicates_entries() {
        let current = OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin");
        let home = Path::new("/Users/test");
        let combined = augmented_tool_path_from(
            Some(current),
            Some(home),
            &["/custom/bin/yt-dlp", "/custom/bin/ffmpeg", "relative-tool"],
        );
        let entries: Vec<PathBuf> = std::env::split_paths(&combined).collect();
        assert_eq!(
            entries,
            vec![
                PathBuf::from("/usr/bin"),
                PathBuf::from("/bin"),
                PathBuf::from("/usr/sbin"),
                PathBuf::from("/sbin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/custom/bin"),
                PathBuf::from("/opt/homebrew/sbin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/usr/local/sbin"),
                PathBuf::from("/Users/test/.deno/bin"),
                PathBuf::from("/Users/test/.bun/bin"),
                PathBuf::from("/Users/test/.local/bin"),
                PathBuf::from("/Users/test/.cargo/bin"),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn find_in_path_returns_executable_only() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let subdir_named_deno = dir.path().join("dir-entry");
        let non_exec_dir = dir.path().join("noexec");
        let exec_dir = dir.path().join("exec");
        std::fs::create_dir_all(subdir_named_deno.join("deno")).unwrap();
        std::fs::create_dir_all(&non_exec_dir).unwrap();
        std::fs::create_dir_all(&exec_dir).unwrap();

        let non_exec = non_exec_dir.join("deno");
        std::fs::write(&non_exec, "#!/bin/sh\n").unwrap();
        let mut perms = std::fs::metadata(&non_exec).unwrap().permissions();
        perms.set_mode(0o644);
        std::fs::set_permissions(&non_exec, perms).unwrap();

        let exec = exec_dir.join("deno");
        std::fs::write(&exec, "#!/bin/sh\n").unwrap();
        let mut perms = std::fs::metadata(&exec).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&exec, perms).unwrap();

        let search_path = std::env::join_paths([
            dir.path().join("missing"),
            subdir_named_deno,
            non_exec_dir,
            exec_dir,
        ])
        .unwrap();
        assert_eq!(find_in_path("deno", &search_path), Some(exec));
        assert_eq!(find_in_path("missing-bin", &search_path), None);
    }
}
