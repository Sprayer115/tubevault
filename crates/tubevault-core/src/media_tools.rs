use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    let output = Command::new(path).arg(version_arg).output().ok()?;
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

pub fn needs_wkwebview_transcode(
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
    ext: &str,
) -> bool {
    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
    let video = video_codec
        .map(|codec| codec.to_ascii_lowercase())
        .filter(|codec| codec != "none" && !codec.is_empty());
    let audio = audio_codec
        .map(|codec| codec.to_ascii_lowercase())
        .filter(|codec| codec != "none" && !codec.is_empty());

    if video.is_none() {
        return match ext.as_str() {
            "mp3" | "wav" => false,
            "m4a" => !matches!(audio.as_deref(), None | Some("aac" | "mp4a" | "mp3")),
            _ => true,
        };
    }
    if !matches!(ext.as_str(), "mp4" | "m4v" | "mov") {
        return true;
    }
    let video_supported = video.as_deref().is_some_and(|codec| {
        matches!(codec, "h264" | "hevc" | "h265")
            || codec.starts_with("avc1")
            || codec.starts_with("hvc1")
            || codec.starts_with("hev1")
    });
    let audio_supported = audio.as_deref().is_none_or(|codec| {
        matches!(codec, "aac" | "mp3" | "alac") || codec.starts_with("mp4a")
    });
    !(video_supported && audio_supported)
}

pub fn transcode_to_wkwebview_mp4(
    ffmpeg_path: &str,
    input: &Path,
    output: &Path,
    is_4k_or_hdr: bool,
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
        command.arg("-y").arg("-i").arg(input).args(["-c:v", encoder]);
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
        match command.arg(output).output() {
            Ok(result) if result.status.success() => return Ok(()),
            Ok(result) => errors.push(format!(
                "{}: {}",
                encoder,
                String::from_utf8_lossy(&result.stderr).trim()
            )),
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
    fn incompatible_codecs_and_containers_need_transcoding() {
        for codec in ["vp9", "vp09", "av1", "av01"] {
            assert!(needs_wkwebview_transcode(Some(codec), Some("aac"), "mp4"));
        }
        assert!(needs_wkwebview_transcode(Some("h264"), Some("opus"), "mp4"));
        assert!(needs_wkwebview_transcode(Some("h264"), Some("vorbis"), "mkv"));
        assert!(needs_wkwebview_transcode(Some("h264"), Some("aac"), "webm"));
        assert!(needs_wkwebview_transcode(None, Some("opus"), "m4a"));
        assert!(needs_wkwebview_transcode(None, Some("opus"), "opus"));
    }

    #[test]
    fn parses_frame_rate_fractions() {
        assert_eq!(parse_fraction(Some("30000/1001")), Some(29.97002997002997));
        assert_eq!(parse_fraction(Some("0/0")), None);
        assert_eq!(parse_fraction(Some("25")), Some(25.0));
    }
}
