use std::ffi::OsStr;
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::media_tools::{augmented_tool_path, find_in_path, needs_wkwebview_transcode};
use crate::models::{
    Chapter, CookieSource, FormatStream, MediaType, QualityPreset, QualityPresetOption, Settings,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeInfo {
    pub youtube_id: Option<String>,
    pub title: String,
    pub channel: String,
    pub description: String,
    pub duration_sec: f64,
    pub thumbnail_url: Option<String>,
    pub chapters: Vec<Chapter>,
    pub presets: Vec<QualityPresetOption>,
    pub formats: Vec<FormatStream>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct YtDlpProgress {
    pub status: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bytes_per_sec: Option<u64>,
    pub eta_sec: Option<u64>,
}

impl YtDlpProgress {
    pub fn progress_pct(&self) -> f64 {
        self.total_bytes
            .filter(|total| *total > 0)
            .map(|total| (self.downloaded_bytes as f64 * 100.0 / total as f64).clamp(0.0, 100.0))
            .unwrap_or(0.0)
    }
}

pub fn validate_http_url(raw: &str) -> CoreResult<url::Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err(CoreError::InvalidInput("Ungültige URL".into()));
    }
    let parsed = url::Url::parse(trimmed)
        .map_err(|error| CoreError::InvalidInput(format!("Ungültige URL: {}", error)))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(CoreError::InvalidInput(
            "Nur http:// oder https:// URLs werden unterstützt".into(),
        ));
    }
    Ok(parsed)
}

fn valid_youtube_id(id: &str) -> bool {
    id.len() == 11
        && id.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub fn extract_youtube_id(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let host = parsed
        .host_str()?
        .trim_start_matches("www.")
        .trim_start_matches("m.")
        .trim_start_matches("music.");
    let segments: Vec<_> = parsed.path_segments()?.filter(|part| !part.is_empty()).collect();
    let candidate = if host == "youtu.be" {
        segments.first().map(|id| (*id).to_string())
    } else if matches!(host, "youtube.com" | "youtube-nocookie.com") {
        match segments.as_slice() {
            ["watch"] => parsed
                .query_pairs()
                .find(|(key, _)| key == "v")
                .map(|(_, value)| value.into_owned()),
            ["shorts" | "live" | "embed", id] => Some((*id).to_string()),
            _ => None,
        }
    } else {
        None
    }?;
    valid_youtube_id(&candidate).then_some(candidate)
}

pub fn cookie_args(settings: &Settings) -> Vec<String> {
    cookie_args_with_firefox_dir(settings, &crate::firefox::default_firefox_dir())
}

fn cookie_args_with_firefox_dir(settings: &Settings, firefox_dir: &std::path::Path) -> Vec<String> {
    match settings.cookie_source {
        CookieSource::Firefox => vec![
            "--cookies-from-browser".into(),
            match settings.firefox_profile.as_deref().filter(|p| !p.is_empty()) {
                Some(profile) => {
                    let resolved = crate::firefox::resolve_profile_path_from_dir(firefox_dir, profile)
                        .unwrap_or_else(|| profile.to_string());
                    format!("firefox:{}", resolved)
                }
                None => "firefox".into(),
            },
        ],
        CookieSource::Chrome => vec!["--cookies-from-browser".into(), "chrome".into()],
        CookieSource::Safari => vec!["--cookies-from-browser".into(), "safari".into()],
        CookieSource::CookiesTxt => settings
            .cookies_txt_path
            .as_deref()
            .filter(|path| !path.is_empty())
            .map(|path| vec!["--cookies".into(), path.into()])
            .unwrap_or_default(),
        CookieSource::None => Vec::new(),
    }
}

fn optional_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .filter(|text| !text.is_empty() && *text != "none")
        .map(str::to_string)
}

fn stream_size(format: &Value, duration_sec: f64) -> Option<u64> {
    format
        .get("filesize")
        .and_then(Value::as_u64)
        .or_else(|| format.get("filesize_approx").and_then(Value::as_u64))
        .or_else(|| {
            let kbps = format.get("tbr").and_then(Value::as_f64)?;
            (kbps.is_finite() && kbps > 0.0 && duration_sec > 0.0)
                .then_some((kbps * 1000.0 * duration_sec / 8.0).round() as u64)
        })
}

fn parse_format(format: &Value, duration_sec: f64) -> FormatStream {
    let vcodec = optional_string(format, "vcodec");
    let acodec = optional_string(format, "acodec");
    let width = format.get("width").and_then(Value::as_u64).map(|v| v as u32);
    let height = format.get("height").and_then(Value::as_u64).map(|v| v as u32);
    let has_video = vcodec.is_some() || height.is_some();
    let has_audio = acodec.is_some();
    let resolution = optional_string(format, "resolution").unwrap_or_else(|| match (width, height) {
        (Some(width), Some(height)) => format!("{}x{}", width, height),
        _ if has_audio && !has_video => "Nur Audio".into(),
        _ => "Unbekannt".into(),
    });
    FormatStream {
        format_id: optional_string(format, "format_id").unwrap_or_default(),
        ext: optional_string(format, "ext").unwrap_or_else(|| "mp4".into()),
        resolution,
        width,
        height,
        fps: format.get("fps").and_then(Value::as_f64),
        vcodec,
        acodec,
        filesize_bytes: stream_size(format, duration_sec),
        tbr_kbps: format.get("tbr").and_then(Value::as_f64),
        has_video,
        has_audio,
        format_note: optional_string(format, "format_note").unwrap_or_default(),
    }
}

fn best_stream<'a>(formats: &'a [FormatStream], max_height: Option<u32>, video: bool, prefer_native: bool) -> Option<&'a FormatStream> {
    formats
        .iter()
        .filter(|format| if video { format.has_video } else { format.has_audio })
        .filter(|format| max_height.is_none_or(|max| format.height.unwrap_or(0) <= max))
        .max_by(|a, b| {
            let native_a = if video {
                a.vcodec.as_deref().is_some_and(|codec| codec.starts_with("avc1") || codec == "h264")
            } else {
                a.acodec.as_deref().is_some_and(|codec| codec.starts_with("mp4a") || codec == "aac")
            };
            let native_b = if video {
                b.vcodec.as_deref().is_some_and(|codec| codec.starts_with("avc1") || codec == "h264")
            } else {
                b.acodec.as_deref().is_some_and(|codec| codec.starts_with("mp4a") || codec == "aac")
            };
            let preference = (prefer_native && native_a).cmp(&(prefer_native && native_b));
            // Same resolution: a codec WKWebView plays (H.264/HEVC/VP9) beats AV1, which needs a re-encode.
            let playable = |stream: &FormatStream| {
                video
                    && stream.vcodec.as_deref().is_some_and(|codec| {
                        codec.starts_with("avc1") || codec.starts_with("vp09") || codec.starts_with("hvc1") || codec.starts_with("hev1") || codec == "h264" || codec == "vp9"
                    })
            };
            preference
                .then_with(|| a.height.unwrap_or(0).cmp(&b.height.unwrap_or(0)))
                .then_with(|| playable(a).cmp(&playable(b)))
                .then_with(|| a.tbr_kbps.unwrap_or(0.0).total_cmp(&b.tbr_kbps.unwrap_or(0.0)))
                .then_with(|| a.filesize_bytes.cmp(&b.filesize_bytes))
        })
}

pub fn build_quality_presets(formats: &[FormatStream], _duration_sec: f64) -> Vec<QualityPresetOption> {
    // ADR-0004: VP9 (plays natively in WKWebView) before AV1 (needs a slow re-encode). Highest resolution wins
    // within the VP9 group, so 4K is used whenever YouTube offers it as VP9.
    const BEST: &str = "bestvideo[vcodec~='^vp0?9']+bestaudio[acodec^=mp4a]/bestvideo[vcodec~='^vp0?9']+bestaudio/bestvideo+bestaudio/best";
    const P1080: &str = "bestvideo[height<=1080][vcodec^=avc1]+bestaudio[acodec^=mp4a]/bestvideo[height<=1080][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080]";
    const P720: &str = "bestvideo[height<=720][vcodec^=avc1]+bestaudio[acodec^=mp4a]/bestvideo[height<=720][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720]";
    const P480: &str = "bestvideo[height<=480][vcodec^=avc1]+bestaudio[acodec^=mp4a]/bestvideo[height<=480][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<=480]+bestaudio/best[height<=480]";
    let specs = [
        (QualityPreset::Best4k, "Beste (bis 4K)", BEST, "Beste", MediaType::Video, None),
        (QualityPreset::P1080, "1080p Full HD", P1080, "1080p", MediaType::Video, Some(1080)),
        (QualityPreset::P720, "720p HD", P720, "720p", MediaType::Video, Some(720)),
        (QualityPreset::P480, "480p", P480, "480p", MediaType::Video, Some(480)),
        (QualityPreset::AudioOnly, "Nur Audio (M4A)", "bestaudio[ext=m4a]/bestaudio", "M4A", MediaType::Audio, None),
    ];
    specs
        .into_iter()
        .map(|(preset, label, selector, quality_label, media_type, max_height)| {
            let audio = best_stream(formats, None, false, media_type == MediaType::Video);
            let video = (media_type == MediaType::Video)
                .then(|| best_stream(formats, max_height, true, max_height.is_some()))
                .flatten();
            let available = if media_type == MediaType::Audio {
                audio.is_some()
            } else {
                video.is_some()
            };
            let estimated_bytes = match (video, audio) {
                (Some(video), audio) => video
                    .filesize_bytes
                    .zip(audio.and_then(|stream| stream.filesize_bytes).or(Some(0)))
                    .map(|(video, audio)| video + audio)
                    .or(video.filesize_bytes)
                    .or(audio.and_then(|stream| stream.filesize_bytes)),
                (None, Some(audio)) => audio.filesize_bytes,
                _ => None,
            };
            let needs_transcode = media_type == MediaType::Video
                && video.is_some_and(|stream| {
                    // The merged download is an MP4, so judge the codecs, not the source container.
                    needs_wkwebview_transcode(
                        stream.vcodec.as_deref(),
                        audio.and_then(|stream| stream.acodec.as_deref()),
                        "mp4",
                    )
                });
            QualityPresetOption {
                preset,
                label: label.into(),
                format_selector: selector.into(),
                quality_label: quality_label.into(),
                media_type,
                estimated_bytes,
                needs_transcode,
                available,
            }
        })
        .collect()
}

pub fn parse_probe_json(json: &str) -> CoreResult<ProbeInfo> {
    let root: Value = serde_json::from_str(json)?;
    if root.get("_type").and_then(Value::as_str) == Some("playlist") {
        return Err(CoreError::InvalidInput("Playlists werden nicht unterstützt".into()));
    }
    let duration_sec = root
        .get("duration")
        .and_then(Value::as_f64)
        .filter(|duration| duration.is_finite() && *duration >= 0.0)
        .unwrap_or(0.0);
    let formats = root
        .get("formats")
        .and_then(Value::as_array)
        .map(|formats| {
            formats
                .iter()
                .filter(|format| format.get("format_id").is_some())
                .map(|format| parse_format(format, duration_sec))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let chapters = root
        .get("chapters")
        .and_then(Value::as_array)
        .map(|chapters| {
            chapters
                .iter()
                .filter_map(|chapter| {
                    Some(Chapter {
                        title: optional_string(chapter, "title").unwrap_or_else(|| "Kapitel".into()),
                        start_sec: chapter.get("start_time")?.as_f64()?,
                        end_sec: chapter.get("end_time")?.as_f64()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let title = optional_string(&root, "title").unwrap_or_else(|| "Unbenannt".into());
    let channel = optional_string(&root, "channel")
        .or_else(|| optional_string(&root, "uploader"))
        .unwrap_or_else(|| "_Importiert".into());
    Ok(ProbeInfo {
        youtube_id: optional_string(&root, "id"),
        title,
        channel,
        description: optional_string(&root, "description").unwrap_or_default(),
        duration_sec,
        thumbnail_url: optional_string(&root, "thumbnail"),
        chapters,
        presets: build_quality_presets(&formats, duration_sec),
        formats,
    })
}

/// Returns explicit `--js-runtimes` flags only when `deno` (yt-dlp's default) is absent from `path`.
pub(crate) fn js_runtime_args_for_path(path: &OsStr) -> Vec<String> {
    if find_in_path("deno", path).is_some() {
        return Vec::new();
    }
    for (runtime, binary) in [("node", "node"), ("bun", "bun"), ("quickjs", "qjs")] {
        if let Some(bin_path) = find_in_path(binary, path) {
            return vec![
                "--js-runtimes".into(),
                format!("{runtime}:{}", bin_path.display()),
            ];
        }
    }
    tracing::warn!("Keine unterstützte JavaScript-Laufzeit (deno/node/bun/qjs) im PATH gefunden");
    Vec::new()
}

pub fn probe_url(settings: &Settings, url: &str) -> CoreResult<ProbeInfo> {
    let parsed = validate_http_url(url)?;
    let tool_path = augmented_tool_path(&[
        &settings.ytdlp_path,
        &settings.ffmpeg_path,
        &settings.ffprobe_path,
    ]);
    let output = Command::new(&settings.ytdlp_path)
        .env("PATH", &tool_path)
        .args(["--dump-single-json", "--no-playlist"])
        .args(js_runtime_args_for_path(&tool_path))
        .args(cookie_args(settings))
        .arg("--")
        .arg(parsed.as_str())
        .output()?;
    if !output.status.success() {
        return Err(CoreError::ExternalTool(format!(
            "yt-dlp: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        tracing::debug!(stderr = %stderr.trim(), "yt-dlp Warnung beim Laden der Video-Infos");
    }
    parse_probe_json(std::str::from_utf8(&output.stdout).map_err(|error| {
        CoreError::InvalidInput(format!("yt-dlp lieferte kein UTF-8: {}", error))
    })?)
}

fn parse_optional_u64(value: &str) -> Option<u64> {
    if matches!(value.trim(), "" | "NA" | "N/A" | "None" | "none" | "null") {
        return None;
    }
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite() && *number >= 0.0)
        .map(|number| number.round() as u64)
}

pub fn parse_progress_line(line: &str) -> Option<YtDlpProgress> {
    let start = line.find("TVPROG|")?;
    let payload = &line[start + "TVPROG|".len()..];
    let mut fields = payload.trim_end().split('|');
    let status = fields.next()?.trim();
    if status.is_empty() {
        return None;
    }
    let downloaded_bytes = parse_optional_u64(fields.next()?).unwrap_or(0);
    let total_raw = fields.next()?;
    let total_est_raw = fields.next()?;
    let speed_raw = fields.next()?;
    let eta_raw = fields.next()?;
    let total_bytes = parse_optional_u64(total_raw).or_else(|| parse_optional_u64(total_est_raw));
    let speed_bytes_per_sec = parse_optional_u64(speed_raw);
    let eta_sec = parse_optional_u64(eta_raw);
    Some(YtDlpProgress {
        status: status.to_string(),
        downloaded_bytes,
        total_bytes,
        speed_bytes_per_sec,
        eta_sec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_supported_youtube_urls_only() {
        for url in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?t=42",
            "https://youtube.com/shorts/dQw4w9WgXcQ",
            "https://m.youtube.com/live/dQw4w9WgXcQ?feature=share",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
        ] {
            assert_eq!(extract_youtube_id(url).as_deref(), Some("dQw4w9WgXcQ"), "{}", url);
        }
        assert_eq!(extract_youtube_id("https://youtube.com/watch?v=too-short"), None);
        assert_eq!(extract_youtube_id("https://example.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(extract_youtube_id("not a URL"), None);
    }

    #[test]
    fn builds_cookie_arguments() {
        let firefox_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            firefox_dir.path().join("profiles.ini"),
            "[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/obfh5d2m.default-release\n",
        )
        .unwrap();
        let mut settings = test_settings();
        assert_eq!(
            cookie_args_with_firefox_dir(&settings, firefox_dir.path()),
            ["--cookies-from-browser", "firefox"]
        );
        settings.firefox_profile = Some("default-release".into());
        assert_eq!(
            cookie_args_with_firefox_dir(&settings, firefox_dir.path())[1],
            format!(
                "firefox:{}",
                firefox_dir
                    .path()
                    .join("Profiles/obfh5d2m.default-release")
                    .display()
            )
        );
        settings.firefox_profile = Some("custom-profile".into());
        assert_eq!(
            cookie_args_with_firefox_dir(&settings, firefox_dir.path())[1],
            "firefox:custom-profile"
        );
        settings.cookie_source = CookieSource::CookiesTxt;
        settings.cookies_txt_path = Some("/tmp/cookies.txt".into());
        assert_eq!(
            cookie_args_with_firefox_dir(&settings, firefox_dir.path()),
            ["--cookies", "/tmp/cookies.txt"]
        );
        settings.cookie_source = CookieSource::None;
        assert!(cookie_args_with_firefox_dir(&settings, firefox_dir.path()).is_empty());
    }

    #[test]
    fn parses_progress_with_estimates_and_missing_values() {
        let progress = parse_progress_line(
            "download:TVPROG|downloading|50.5|NA|200.2|10.9|15.0",
        )
        .unwrap();
        assert_eq!(progress.downloaded_bytes, 51);
        assert_eq!(progress.total_bytes, Some(200));
        assert_eq!(progress.speed_bytes_per_sec, Some(11));
        assert_eq!(progress.eta_sec, Some(15));
        assert!((progress.progress_pct() - 25.5).abs() < 0.01);
        let finished = parse_progress_line("TVPROG|finished|100|100|None|NA|None").unwrap();
        assert_eq!(finished.total_bytes, Some(100));
        assert_eq!(finished.speed_bytes_per_sec, None);
        assert_eq!(finished.eta_sec, None);
        assert!(parse_progress_line("ordinary yt-dlp output").is_none());
        assert!(parse_progress_line("TVPROG|downloading|10|NA").is_none());
    }

    #[test]
    fn parses_probe_metadata_and_presets() {
        let json = r##"{
          "id":"dQw4w9WgXcQ", "title":"Ein Titel", "uploader":"Ein Kanal",
          "description":"Beschreibung", "duration":100, "thumbnail":"https://img.test/v.jpg",
          "chapters":[{"title":"Intro","start_time":0,"end_time":12.5}],
          "formats":[
            {"format_id":"audio","ext":"m4a","acodec":"mp4a.40.2","vcodec":"none","tbr":128},
            {"format_id":"hd","ext":"mp4","vcodec":"avc1.640028","acodec":"none","height":1080,"width":1920,"fps":30,"tbr":4000,"filesize":50000000},
            {"format_id":"4k","ext":"webm","vcodec":"vp09.00.50.08","acodec":"none","height":2160,"width":3840,"filesize_approx":90000000,"tbr":7000}
          ]
        }"##;
        let probe = parse_probe_json(json).unwrap();
        assert_eq!(probe.youtube_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(probe.channel, "Ein Kanal");
        assert_eq!(probe.chapters[0].end_sec, 12.5);
        assert_eq!(probe.presets.len(), 5);
        assert_eq!(probe.presets[1].quality_label, "1080p");
        assert!(!probe.presets[1].needs_transcode);
        // ADR-0004: 4K as VP9 plays natively, so no re-encode is announced.
        assert!(!probe.presets[0].needs_transcode);
        assert!(probe.presets[0].format_selector.starts_with("bestvideo[vcodec~='^vp0?9']"));
        assert!(probe.presets[4].available);
        assert_eq!(probe.formats[0].filesize_bytes, Some(1_600_000));
        assert_eq!(probe.presets[1].estimated_bytes, Some(51_600_000));
    }

    #[test]
    fn best_preset_prefers_vp9_over_av1_at_the_same_resolution() {
        let json = r##"{
          "id":"abcdefghijk", "title":"T", "uploader":"K", "duration":100,
          "formats":[
            {"format_id":"audio","ext":"m4a","acodec":"mp4a.40.2","vcodec":"none","tbr":128},
            {"format_id":"av1","ext":"mp4","vcodec":"av01.0.12M.08","acodec":"none","height":2160,"width":3840,"tbr":9000},
            {"format_id":"vp9","ext":"webm","vcodec":"vp09.00.50.08","acodec":"none","height":2160,"width":3840,"tbr":7000}
          ]
        }"##;
        let probe = parse_probe_json(json).unwrap();
        assert!(!probe.presets[0].needs_transcode, "VP9 must win over the higher-bitrate AV1");
    }

    #[test]
    fn av1_only_best_preset_announces_a_transcode() {
        let json = r##"{
          "id":"abcdefghijk", "title":"T", "uploader":"K", "duration":100,
          "formats":[
            {"format_id":"audio","ext":"m4a","acodec":"mp4a.40.2","vcodec":"none","tbr":128},
            {"format_id":"av1","ext":"mp4","vcodec":"av01.0.12M.08","acodec":"none","height":2160,"width":3840,"tbr":9000}
          ]
        }"##;
        let probe = parse_probe_json(json).unwrap();
        assert!(probe.presets[0].needs_transcode);
    }

    #[test]
    fn best_preset_matches_vp9_reported_as_vp9_without_zero() {
        let json = r##"{
          "id":"SEzKvOl67cU", "title":"T", "uploader":"K", "duration":100,
          "formats":[
            {"format_id":"140","ext":"m4a","acodec":"mp4a.40.2","vcodec":"none","tbr":129},
            {"format_id":"399","ext":"mp4","vcodec":"av01.0.09M.08","acodec":"none","height":1080,"width":1920,"tbr":9000},
            {"format_id":"303","ext":"webm","vcodec":"vp9","acodec":"none","height":1080,"width":1920,"tbr":1461}
          ]
        }"##;
        let probe = parse_probe_json(json).unwrap();
        assert!(!probe.presets[0].needs_transcode);
        assert_eq!(
            probe.presets[0].format_selector,
            "bestvideo[vcodec~='^vp0?9']+bestaudio[acodec^=mp4a]/bestvideo[vcodec~='^vp0?9']+bestaudio/bestvideo+bestaudio/best"
        );
    }

    #[cfg(unix)]
    #[test]
    fn probe_url_adds_tool_directory_to_path_for_js_runtime_discovery() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let tool_dir = dir.path().join("custom-bin");
        std::fs::create_dir_all(&tool_dir).unwrap();
        let fake_ytdlp = tool_dir.join("yt-dlp");
        std::fs::write(
            &fake_ytdlp,
            format!(
                "#!/bin/sh\ncase \":$PATH:\" in\n  *:{}:*) ;;\n  *) echo 'ERROR: [youtube] SEzKvOl67cU: Requested format is not available. Use --list-formats for a list of available formats' >&2; exit 1 ;;\nesac\ncase \" $* \" in\n  *\" --dump-single-json \"*) ;;\n  *) echo 'missing --dump-single-json' >&2; exit 2 ;;\nesac\ncase \" $* \" in\n  *\" --no-warnings \"*) echo 'unexpected --no-warnings' >&2; exit 2 ;;\nesac\nprintf '%s' '{{\"id\":\"SEzKvOl67cU\",\"title\":\"OK\",\"uploader\":\"K\",\"duration\":10,\"formats\":[]}}'\n",
                tool_dir.display()
            ),
        )
        .unwrap();
        let mut perms = std::fs::metadata(&fake_ytdlp).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake_ytdlp, perms).unwrap();

        let mut settings = test_settings();
        settings.cookie_source = CookieSource::None;
        settings.ytdlp_path = fake_ytdlp.to_string_lossy().into_owned();

        let probe = probe_url(&settings, "https://www.youtube.com/watch?v=SEzKvOl67cU").unwrap();
        assert_eq!(probe.youtube_id.as_deref(), Some("SEzKvOl67cU"));
    }

    #[cfg(unix)]
    #[test]
    fn js_runtime_args_prefer_deno_default_and_fallback_to_node_bun_quickjs() {
        use std::os::unix::fs::PermissionsExt;

        let make_exec = |dir: &std::path::Path, name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            let mut perms = std::fs::metadata(&path).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&path, perms).unwrap();
            path
        };

        let dir_with_deno = tempfile::tempdir().unwrap();
        make_exec(dir_with_deno.path(), "deno");
        make_exec(dir_with_deno.path(), "node");
        assert!(js_runtime_args_for_path(dir_with_deno.path().as_os_str()).is_empty());

        let dir_node_only = tempfile::tempdir().unwrap();
        let node_path = make_exec(dir_node_only.path(), "node");
        make_exec(dir_node_only.path(), "bun");
        make_exec(dir_node_only.path(), "qjs");
        assert_eq!(
            js_runtime_args_for_path(dir_node_only.path().as_os_str()),
            vec!["--js-runtimes".to_string(), format!("node:{}", node_path.display())]
        );

        let dir_bun_only = tempfile::tempdir().unwrap();
        let bun_path = make_exec(dir_bun_only.path(), "bun");
        make_exec(dir_bun_only.path(), "qjs");
        assert_eq!(
            js_runtime_args_for_path(dir_bun_only.path().as_os_str()),
            vec!["--js-runtimes".to_string(), format!("bun:{}", bun_path.display())]
        );

        let dir_quickjs_only = tempfile::tempdir().unwrap();
        let qjs_path = make_exec(dir_quickjs_only.path(), "qjs");
        assert_eq!(
            js_runtime_args_for_path(dir_quickjs_only.path().as_os_str()),
            vec!["--js-runtimes".to_string(), format!("quickjs:{}", qjs_path.display())]
        );

        let dir_empty = tempfile::tempdir().unwrap();
        assert!(js_runtime_args_for_path(dir_empty.path().as_os_str()).is_empty());
    }

    fn test_settings() -> Settings {
        Settings {
            library_dir: "/tmp/library".into(),
            cookie_source: CookieSource::Firefox,
            firefox_profile: None,
            cookies_txt_path: None,
            default_quality: QualityPreset::P1080,
            max_concurrent_downloads: 2,
            sponsorblock_enabled: false,
            theme: crate::models::ThemeMode::System,
            ytdlp_path: "yt-dlp".into(),
            ffmpeg_path: "ffmpeg".into(),
            ffprobe_path: "ffprobe".into(),
            network_policy_mode: crate::models::NetworkPolicyMode::AllowAll,
            unknown_network_behavior: crate::models::UnknownNetworkBehavior::Pause,
        }
    }
}
