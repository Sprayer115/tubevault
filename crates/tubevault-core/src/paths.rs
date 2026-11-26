use std::path::{Component, Path, PathBuf};

/// Makes one user-controlled path component safe for APFS and portable backups.
pub fn sanitize_segment(input: &str, fallback: &str) -> String {
    let mut collapsed = String::with_capacity(input.len());
    let mut whitespace = false;
    for character in input.chars() {
        if character.is_whitespace() || character.is_control() {
            whitespace = true;
        } else if matches!(character, '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            whitespace = true;
        } else {
            if whitespace && !collapsed.is_empty() {
                collapsed.push(' ');
            }
            whitespace = false;
            collapsed.push(character);
        }
    }
    let trimmed = collapsed.trim_matches(|c: char| c == '.' || c == ' ');
    let result: String = trimmed.chars().take(120).collect();
    let result = result.trim_end_matches(|c: char| c == '.' || c == ' ');
    if result.is_empty() {
        fallback.to_string()
    } else {
        result.to_string()
    }
}

pub fn build_managed_relative_path(
    channel: &str,
    title: &str,
    youtube_id: Option<&str>,
    quality_label: &str,
    ext: &str,
) -> String {
    let channel = sanitize_segment(channel, "_Importiert");
    let title = sanitize_segment(title, "Unbenannt");
    let quality = sanitize_segment(quality_label, "Original");
    let ext = sanitize_segment(ext.trim_start_matches('.'), "mp4");
    let filename = match youtube_id {
        Some(id) if !id.trim().is_empty() => format!(
            "{} [{}] ({}).{}",
            title,
            sanitize_segment(id, "unbekannt"),
            quality,
            ext
        ),
        _ => format!("{} ({}).{}", title, quality, ext),
    };
    Path::new(&channel).join(filename).to_string_lossy().into_owned()
}

pub(crate) fn checked_managed_path(library_dir: &Path, stored_path: &str) -> Option<PathBuf> {
    let path = Path::new(stored_path);
    if stored_path.trim().is_empty() || path.is_absolute() {
        return None;
    }
    let mut result = library_dir.to_path_buf();
    for component in path.components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(result)
}

pub fn resolve_video_path(library_dir: &Path, stored_path: &str, is_managed: bool) -> PathBuf {
    if is_managed {
        // Invalid database paths deliberately resolve to the directory itself, never outside it.
        checked_managed_path(library_dir, stored_path)
            .unwrap_or_else(|| library_dir.to_path_buf())
    } else {
        PathBuf::from(stored_path)
    }
}

pub fn make_unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unbenannt");
    let extension = path.extension().and_then(|s| s.to_str());
    for index in 2u32.. {
        let filename = match extension {
            Some(ext) => format!("{} ({}).{}", stem, index, ext),
            None => format!("{} ({})", stem, index),
        };
        let candidate = parent.join(filename);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

pub fn app_thumbnails_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("thumbnails")
}

pub fn app_db_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("tubevault.sqlite")
}

pub fn tmp_download_dir(library_dir: &Path, download_id: &str) -> PathBuf {
    library_dir
        .join(".tmp")
        .join(sanitize_segment(download_id, "download"))
}

pub(crate) fn move_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(source, destination) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            std::fs::copy(source, destination)?;
            std::fs::remove_file(source).map_err(|_| rename_error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_segments_on_character_boundaries() {
        assert_eq!(sanitize_segment(" A/B: C*? \n\tD. ", "x"), "A B C D");
        assert_eq!(sanitize_segment("... /: ...", "Fallback"), "Fallback");
        assert_eq!(sanitize_segment("a\u{0}b", "x"), "a b");
        let long = "ä".repeat(130);
        let sanitized = sanitize_segment(&long, "x");
        assert_eq!(sanitized.chars().count(), 120);
        assert!(sanitized.is_char_boundary(sanitized.len()));
    }

    #[test]
    fn builds_download_and_import_paths() {
        assert_eq!(
            build_managed_relative_path("Kanal", "Titel", Some("abc123"), "1080p", ".mp4"),
            "Kanal/Titel [abc123] (1080p).mp4"
        );
        assert_eq!(
            build_managed_relative_path("", "Titel", None, "Audio", "m4a"),
            "_Importiert/Titel (Audio).m4a"
        );
    }

    #[test]
    fn managed_paths_cannot_escape_the_library() {
        let library = Path::new("/library");
        assert_eq!(
            resolve_video_path(library, "Channel/video.mp4", true),
            library.join("Channel/video.mp4")
        );
        for traversal in ["../secret", "a/../../secret", "/etc/passwd"] {
            let resolved = resolve_video_path(library, traversal, true);
            assert!(resolved.starts_with(library));
            assert!(checked_managed_path(library, traversal).is_none());
        }
        assert_eq!(
            resolve_video_path(library, "/external/movie.mkv", false),
            PathBuf::from("/external/movie.mkv")
        );
    }

    #[test]
    fn finds_unique_filenames() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("Video.mp4");
        std::fs::write(&original, b"one").unwrap();
        let second = make_unique_path(&original);
        std::fs::write(&second, b"two").unwrap();
        assert_eq!(second.file_name().unwrap(), "Video (2).mp4");
        assert_eq!(
            make_unique_path(&original).file_name().unwrap(),
            "Video (3).mp4"
        );
    }
}
