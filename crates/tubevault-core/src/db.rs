use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use chrono::Utc;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::media_tools::binary_fallback;
use crate::models::*;
use crate::paths::{app_db_path, resolve_video_path};

const VIDEO_COLUMNS: &str = "id, youtube_id, source_url, title, channel, description, duration_sec, file_path, is_managed_file, file_size_bytes, width, height, fps, video_codec, audio_codec, media_type, quality_label, thumbnail_path, chapters_json, watch_position_sec, watched, origin, created_at, last_watched_at";
const DOWNLOAD_COLUMNS: &str = "id, url, youtube_id, title, channel, local_thumbnail_path, thumbnail_url, format_selector, quality_label, media_type, keep_original_codec, include_sponsorblock, needs_transcode, temp_dir, status, progress_pct, speed_bytes_per_sec, eta_sec, downloaded_bytes, total_bytes, error_message, video_id, chapters_json, collection_ids_json, pause_reason, manual_override, retry_count, next_retry_at, created_at, updated_at";

#[derive(Clone)]
pub struct Db {
    pub(crate) connection: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(app_data_dir: &Path) -> CoreResult<Self> {
        std::fs::create_dir_all(app_data_dir)?;
        Self::from_connection(Connection::open(app_db_path(app_data_dir))?)
    }

    pub fn open_in_memory() -> CoreResult<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> CoreResult<Self> {
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        connection.pragma_update(None, "busy_timeout", 5000)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS videos (
                id TEXT PRIMARY KEY,
                youtube_id TEXT,
                source_url TEXT,
                title TEXT NOT NULL,
                channel TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                duration_sec REAL NOT NULL DEFAULT 0,
                file_path TEXT NOT NULL,
                is_managed_file INTEGER NOT NULL,
                file_size_bytes INTEGER NOT NULL DEFAULT 0,
                width INTEGER,
                height INTEGER,
                fps REAL,
                video_codec TEXT,
                audio_codec TEXT,
                media_type TEXT NOT NULL,
                quality_label TEXT NOT NULL,
                thumbnail_path TEXT,
                chapters_json TEXT NOT NULL DEFAULT '[]',
                watch_position_sec REAL NOT NULL DEFAULT 0,
                watched INTEGER NOT NULL DEFAULT 0,
                origin TEXT NOT NULL,
                created_at TEXT NOT NULL,
                last_watched_at TEXT
            );
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                youtube_id TEXT,
                title TEXT NOT NULL,
                channel TEXT NOT NULL,
                local_thumbnail_path TEXT,
                thumbnail_url TEXT,
                format_selector TEXT NOT NULL,
                quality_label TEXT NOT NULL,
                media_type TEXT NOT NULL,
                keep_original_codec INTEGER NOT NULL,
                include_sponsorblock INTEGER NOT NULL,
                needs_transcode INTEGER NOT NULL,
                temp_dir TEXT NOT NULL,
                status TEXT NOT NULL,
                progress_pct REAL NOT NULL DEFAULT 0,
                speed_bytes_per_sec INTEGER,
                eta_sec INTEGER,
                downloaded_bytes INTEGER NOT NULL DEFAULT 0,
                total_bytes INTEGER,
                error_message TEXT,
                video_id TEXT,
                chapters_json TEXT NOT NULL DEFAULT '[]',
                collection_ids_json TEXT NOT NULL DEFAULT '[]',
                pause_reason TEXT,
                manual_override INTEGER NOT NULL DEFAULT 0,
                retry_count INTEGER NOT NULL DEFAULT 0,
                next_retry_at TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS known_networks (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                ssid TEXT,
                interface_name TEXT,
                is_hotspot INTEGER NOT NULL DEFAULT 0,
                allowed INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS collections (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS video_collections (
                video_id TEXT NOT NULL REFERENCES videos(id) ON DELETE CASCADE,
                collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                PRIMARY KEY (video_id, collection_id)
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_videos_youtube_id ON videos(youtube_id);
            CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status);",
        )?;
        let download_columns: HashSet<String> = connection
            .prepare("PRAGMA table_info(downloads)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<Result<_, _>>()?;
        for (name, declaration) in [
            ("chapters_json", "TEXT NOT NULL DEFAULT '[]'"),
            ("pause_reason", "TEXT"),
            ("manual_override", "INTEGER NOT NULL DEFAULT 0"),
            ("retry_count", "INTEGER NOT NULL DEFAULT 0"),
            ("next_retry_at", "TEXT"),
        ] {
            if !download_columns.contains(name) {
                connection.execute(
                    &format!("ALTER TABLE downloads ADD COLUMN {} {}", name, declaration),
                    [],
                )?;
            }
        }
        let db = Self {
            connection: Arc::new(Mutex::new(connection)),
        };
        db.ensure_default_settings()?;
        Ok(db)
    }

    pub(crate) fn lock(&self) -> CoreResult<MutexGuard<'_, Connection>> {
        self.connection.lock().map_err(|_| {
            CoreError::InvalidInput("Datenbank-Sperre konnte nicht wiederhergestellt werden".into())
        })
    }

    fn ensure_default_settings(&self) -> CoreResult<()> {
        let defaults = default_settings();
        self.save_settings_if_missing(&defaults)
    }

    fn save_settings_if_missing(&self, settings: &Settings) -> CoreResult<()> {
        let connection = self.lock()?;
        for (key, value) in settings_values(settings) {
            connection.execute(
                "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
        }
        Ok(())
    }

    pub fn get_settings(&self) -> CoreResult<Settings> {
        self.ensure_default_settings()?;
        let connection = self.lock()?;
        let mut statement = connection.prepare("SELECT key, value FROM settings")?;
        let values = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<Result<HashMap<_, _>, _>>()?;
        let defaults = default_settings();
        let value = |key: &str| values.get(key).map(String::as_str);
        Ok(Settings {
            library_dir: value("library_dir").unwrap_or(&defaults.library_dir).into(),
            cookie_source: decode_setting(value("cookie_source"), defaults.cookie_source, "cookieSource")?,
            firefox_profile: nullable_setting(value("firefox_profile")),
            cookies_txt_path: nullable_setting(value("cookies_txt_path")),
            default_quality: decode_setting(value("default_quality"), defaults.default_quality, "defaultQuality")?,
            max_concurrent_downloads: value("max_concurrent_downloads")
                .unwrap_or("2")
                .parse()
                .map_err(|_| CoreError::InvalidInput("maxConcurrentDownloads ist ungültig".into()))?,
            sponsorblock_enabled: value("sponsorblock_enabled")
                .unwrap_or("false")
                .parse()
                .map_err(|_| CoreError::InvalidInput("sponsorblockEnabled ist ungültig".into()))?,
            theme: decode_setting(value("theme"), defaults.theme, "theme")?,
            ytdlp_path: value("ytdlp_path").unwrap_or(&defaults.ytdlp_path).into(),
            ffmpeg_path: value("ffmpeg_path").unwrap_or(&defaults.ffmpeg_path).into(),
            ffprobe_path: value("ffprobe_path").unwrap_or(&defaults.ffprobe_path).into(),
            network_policy_mode: decode_setting(value("network_policy_mode"), defaults.network_policy_mode, "networkPolicyMode")?,
            unknown_network_behavior: decode_setting(value("unknown_network_behavior"), defaults.unknown_network_behavior, "unknownNetworkBehavior")?,
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> CoreResult<Settings> {
        validate_settings(settings)?;
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        for (key, value) in settings_values(settings) {
            transaction.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
        }
        transaction.commit()?;
        Ok(settings.clone())
    }

    pub fn list_videos(
        &self,
        query: &ListVideosQuery,
        library_dir: &Path,
        base_url: &str,
        token: &str,
    ) -> CoreResult<Vec<Video>> {
        let mut sql = format!("SELECT {} FROM videos v", VIDEO_COLUMNS);
        let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        if query.collection_id.is_some() {
            sql.push_str(" JOIN video_collections vc ON vc.video_id = v.id AND vc.collection_id = ?");
            values.push(Box::new(query.collection_id.clone().unwrap_or_default()));
        }
        let mut conditions = Vec::new();
        if let Some(search) = query.search.as_deref().filter(|s| !s.trim().is_empty()) {
            conditions.push("(v.title LIKE ? ESCAPE '\\' OR v.channel LIKE ? ESCAPE '\\')");
            let pattern = format!("%{}%", escape_like(search.trim()));
            values.push(Box::new(pattern.clone()));
            values.push(Box::new(pattern));
        }
        conditions.push(match query.filter {
            LibraryFilter::All => "1 = 1",
            LibraryFilter::Unwatched => "v.watched = 0 AND v.watch_position_sec < 1.0",
            LibraryFilter::InProgress => "v.watched = 0 AND v.watch_position_sec >= 1.0",
            LibraryFilter::Watched => "v.watched = 1",
            LibraryFilter::AudioOnly => "v.media_type = 'audio'",
            LibraryFilter::Imported => "v.origin = 'imported'",
        });
        sql.push_str(" WHERE ");
        sql.push_str(&conditions.join(" AND "));
        sql.push_str(match query.sort {
            LibrarySort::Newest => " ORDER BY v.created_at DESC, v.id DESC",
            LibrarySort::Title => " ORDER BY v.title COLLATE NOCASE ASC, v.id ASC",
            LibrarySort::Duration => " ORDER BY v.duration_sec DESC, v.title COLLATE NOCASE ASC",
            LibrarySort::Size => " ORDER BY v.file_size_bytes DESC, v.title COLLATE NOCASE ASC",
        });
        let connection = self.lock()?;
        let mut statement = connection.prepare(&sql)?;
        let videos = statement
            .query_map(params_from_iter(values.iter().map(|value| value.as_ref())), |row| {
                video_from_row(row, library_dir, base_url, token)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        attach_video_collections(&connection, videos)
    }

    pub fn get_video(
        &self,
        id: &str,
        library_dir: &Path,
        base_url: &str,
        token: &str,
    ) -> CoreResult<Video> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM videos v WHERE v.id = ?1",
            VIDEO_COLUMNS
        ))?;
        let video = statement
            .query_row([id], |row| video_from_row(row, library_dir, base_url, token))
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("Video {}", id)))?;
        drop(statement);
        Ok(attach_video_collections(&connection, vec![video])?
            .into_iter()
            .next()
            .expect("one video"))
    }

    pub fn find_videos_by_youtube_id(
        &self,
        youtube_id: &str,
        library_dir: &Path,
        base_url: &str,
        token: &str,
    ) -> CoreResult<Vec<Video>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM videos v WHERE v.youtube_id = ?1 ORDER BY v.created_at DESC",
            VIDEO_COLUMNS
        ))?;
        let videos = statement
            .query_map([youtube_id], |row| video_from_row(row, library_dir, base_url, token))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        attach_video_collections(&connection, videos)
    }

    pub fn insert_video(&self, video: &Video) -> CoreResult<()> {
        let connection = self.lock()?;
        insert_video_with_connection(&connection, video)?;
        set_video_collections_with_connection(&connection, &video.id, &video.collection_ids)?;
        Ok(())
    }

    pub fn update_video(&self, video: &Video) -> CoreResult<()> {
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE videos SET youtube_id=?2, source_url=?3, title=?4, channel=?5, description=?6,
             duration_sec=?7, file_path=?8, is_managed_file=?9, file_size_bytes=?10, width=?11,
             height=?12, fps=?13, video_codec=?14, audio_codec=?15, media_type=?16,
             quality_label=?17, thumbnail_path=?18, chapters_json=?19 WHERE id=?1",
            params![
                video.id, video.youtube_id, video.source_url, video.title, video.channel,
                video.description, video.duration_sec, video.file_path, video.is_managed_file,
                u64_to_i64(video.file_size_bytes), video.width, video.height, video.fps,
                video.video_codec, video.audio_codec, enum_string(video.media_type)?,
                video.quality_label, video.thumbnail_path, serde_json::to_string(&video.chapters)?
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Video {}", video.id)));
        }
        Ok(())
    }

    pub fn update_watch_progress(&self, id: &str, position_sec: f64) -> CoreResult<()> {
        if !position_sec.is_finite() || position_sec < 0.0 {
            return Err(CoreError::InvalidInput("Wiedergabeposition ist ungültig".into()));
        }
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE videos SET watch_position_sec = ?2, last_watched_at = ?3,
             watched = CASE WHEN duration_sec > 0 AND ?2 / duration_sec >= 0.90 THEN 1 ELSE watched END
             WHERE id = ?1",
            params![id, position_sec, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Video {}", id)));
        }
        Ok(())
    }

    pub fn set_video_watched(&self, id: &str, watched: bool) -> CoreResult<()> {
        let connection = self.lock()?;
        let changed = connection.execute(
            "UPDATE videos SET watched = ?2 WHERE id = ?1",
            params![id, watched],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Video {}", id)));
        }
        Ok(())
    }

    pub fn list_watched_for_cleanup(
        &self,
        library_dir: &Path,
        base_url: &str,
        token: &str,
    ) -> CoreResult<Vec<Video>> {
        self.list_videos(
            &ListVideosQuery {
                search: None,
                filter: LibraryFilter::Watched,
                sort: LibrarySort::Size,
                collection_id: None,
            },
            library_dir,
            base_url,
            token,
        )
    }

    pub fn delete_video_record(&self, id: &str) -> CoreResult<DeletedVideo> {
        let connection = self.lock()?;
        let video = connection
            .query_row(
                "SELECT file_path, is_managed_file, thumbnail_path FROM videos WHERE id=?1",
                [id],
                |row| {
                    Ok(DeletedVideo {
                        file_path: row.get(0)?,
                        is_managed_file: row.get(1)?,
                        thumbnail_path: row.get(2)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("Video {}", id)))?;
        connection.execute("DELETE FROM videos WHERE id=?1", [id])?;
        Ok(video)
    }

    pub fn list_collections(&self) -> CoreResult<Vec<Collection>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT c.id, c.name, COUNT(vc.video_id), c.created_at FROM collections c
             LEFT JOIN video_collections vc ON vc.collection_id = c.id
             GROUP BY c.id ORDER BY c.name COLLATE NOCASE",
        )?;
        let collections = statement
            .query_map([], |row| {
                Ok(Collection {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    video_count: row.get::<_, i64>(2)?.max(0) as u64,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(collections)
    }

    pub fn create_collection(&self, name: &str) -> CoreResult<Collection> {
        let name = validate_collection_name(name)?;
        let collection = Collection {
            id: Uuid::new_v4().to_string(),
            name,
            video_count: 0,
            created_at: now(),
        };
        self.lock()?.execute(
            "INSERT INTO collections (id, name, created_at) VALUES (?1, ?2, ?3)",
            params![collection.id, collection.name, collection.created_at],
        )?;
        Ok(collection)
    }

    pub fn rename_collection(&self, id: &str, name: &str) -> CoreResult<Collection> {
        let name = validate_collection_name(name)?;
        let changed = self.lock()?.execute(
            "UPDATE collections SET name=?2 WHERE id=?1",
            params![id, name],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Sammlung {}", id)));
        }
        self.list_collections()?
            .into_iter()
            .find(|collection| collection.id == id)
            .ok_or_else(|| CoreError::NotFound(format!("Sammlung {}", id)))
    }

    pub fn delete_collection(&self, id: &str) -> CoreResult<()> {
        let changed = self.lock()?.execute("DELETE FROM collections WHERE id=?1", [id])?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Sammlung {}", id)));
        }
        Ok(())
    }

    pub fn set_video_collections(&self, video_id: &str, collection_ids: &[String]) -> CoreResult<()> {
        let connection = self.lock()?;
        set_video_collections_with_connection(&connection, video_id, collection_ids)
    }

    pub fn insert_download(&self, job: &DownloadJob) -> CoreResult<()> {
        self.lock()?.execute(
            "INSERT INTO downloads (id, url, youtube_id, title, channel, local_thumbnail_path,
             thumbnail_url, format_selector, quality_label, media_type, keep_original_codec,
             include_sponsorblock, needs_transcode, temp_dir, status, progress_pct,
             speed_bytes_per_sec, eta_sec, downloaded_bytes, total_bytes, error_message, video_id,
             chapters_json, collection_ids_json, pause_reason, manual_override, retry_count,
             next_retry_at, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30)",
            params![
                job.id, job.url, job.youtube_id, job.title, job.channel, job.local_thumbnail_path,
                job.thumbnail_url, job.format_selector, job.quality_label, enum_string(job.media_type)?,
                job.keep_original_codec, job.include_sponsorblock, job.needs_transcode, job.temp_dir,
                enum_string(job.status)?, job.progress_pct, job.speed_bytes_per_sec, job.eta_sec,
                u64_to_i64(job.downloaded_bytes), job.total_bytes, job.error_message, job.video_id,
                serde_json::to_string(&job.chapters)?, serde_json::to_string(&job.collection_ids)?,
                job.pause_reason.map(enum_string).transpose()?, job.manual_override,
                job.retry_count, job.next_retry_at, job.created_at, job.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_download(&self, id: &str, base_url: &str, token: &str) -> CoreResult<DownloadJob> {
        self.lock()?
            .query_row(
                &format!("SELECT {} FROM downloads WHERE id=?1", DOWNLOAD_COLUMNS),
                [id],
                |row| download_from_row(row, base_url, token),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("Download {}", id)))
    }

    pub fn list_downloads(&self, base_url: &str, token: &str) -> CoreResult<Vec<DownloadJob>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM downloads ORDER BY created_at DESC, id DESC",
            DOWNLOAD_COLUMNS
        ))?;
        let downloads = statement
            .query_map([], |row| download_from_row(row, base_url, token))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(downloads)
    }

    pub fn update_download_thumbnail(&self, id: &str, path: Option<&str>) -> CoreResult<()> {
        self.lock()?.execute(
            "UPDATE downloads SET local_thumbnail_path=?2, updated_at=?3 WHERE id=?1",
            params![id, path, now()],
        )?;
        Ok(())
    }

    pub fn update_progress(&self, id: &str, progress: &DownloadProgressEvent) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET status=?2, progress_pct=?3, speed_bytes_per_sec=?4, eta_sec=?5,
             downloaded_bytes=?6, total_bytes=?7, updated_at=?8 WHERE id=?1",
            params![
                id, enum_string(progress.status)?, progress.progress_pct, progress.speed_bytes_per_sec,
                progress.eta_sec, u64_to_i64(progress.downloaded_bytes), progress.total_bytes, now()
            ],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn update_status(
        &self,
        id: &str,
        status: DownloadStatus,
        error_message: Option<&str>,
        video_id: Option<&str>,
    ) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET status=?2, error_message=?3,
             video_id=COALESCE(?4, video_id), updated_at=?5 WHERE id=?1",
            params![id, enum_string(status)?, error_message, video_id, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn clear_finished(&self) -> CoreResult<u64> {
        Ok(self.lock()?.execute(
            "DELETE FROM downloads WHERE status IN ('completed', 'cancelled')",
            [],
        )? as u64)
    }

    pub fn pending_downloads(&self, base_url: &str, token: &str) -> CoreResult<Vec<DownloadJob>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {} FROM downloads WHERE status IN ('queued','probing','downloading','processing')
             ORDER BY created_at ASC",
            DOWNLOAD_COLUMNS
        ))?;
        let downloads = statement
            .query_map([], |row| download_from_row(row, base_url, token))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(downloads)
    }

    pub fn update_download_pause(
        &self,
        id: &str,
        status: DownloadStatus,
        pause_reason: Option<PauseReason>,
        error_message: Option<&str>,
    ) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET status=?2, pause_reason=?3, error_message=?4, updated_at=?5 WHERE id=?1",
            params![id, enum_string(status)?, pause_reason.map(enum_string).transpose()?, error_message, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn update_download_pause_reason(
        &self,
        id: &str,
        pause_reason: Option<PauseReason>,
    ) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET pause_reason=?2, updated_at=?3 WHERE id=?1",
            params![id, pause_reason.map(enum_string).transpose()?, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn update_download_manual_override(&self, id: &str, manual_override: bool) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET manual_override=?2, updated_at=?3 WHERE id=?1",
            params![id, manual_override, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn update_download_retry(
        &self,
        id: &str,
        retry_count: u32,
        next_retry_at: Option<&str>,
    ) -> CoreResult<()> {
        let changed = self.lock()?.execute(
            "UPDATE downloads SET retry_count=?2, next_retry_at=?3, updated_at=?4 WHERE id=?1",
            params![id, retry_count, next_retry_at, now()],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Download {}", id)));
        }
        Ok(())
    }

    pub fn list_known_networks(&self) -> CoreResult<Vec<KnownNetworkRule>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, name, ssid, interface_name, is_hotspot, allowed, created_at, updated_at
             FROM known_networks ORDER BY name COLLATE NOCASE, id",
        )?;
        let rules = statement
            .query_map([], known_network_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rules)
    }

    pub fn upsert_known_network(&self, rule: &KnownNetworkRule) -> CoreResult<KnownNetworkRule> {
        if rule.name.trim().is_empty() {
            return Err(CoreError::InvalidInput("Netzwerkname darf nicht leer sein".into()));
        }
        let connection = self.lock()?;
        let id = if rule.id.trim().is_empty() {
            Uuid::new_v4().to_string()
        } else {
            rule.id.clone()
        };
        let created_at = connection
            .query_row(
                "SELECT created_at FROM known_networks WHERE id=?1",
                [&id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_else(|| {
                if rule.created_at.is_empty() { now() } else { rule.created_at.clone() }
            });
        let updated_at = if rule.updated_at.is_empty() { now() } else { rule.updated_at.clone() };
        connection.execute(
            "INSERT INTO known_networks
             (id, name, ssid, interface_name, is_hotspot, allowed, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, ssid=excluded.ssid,
             interface_name=excluded.interface_name, is_hotspot=excluded.is_hotspot,
             allowed=excluded.allowed, updated_at=excluded.updated_at",
            params![
                id, rule.name.trim(), rule.ssid, rule.interface_name, rule.is_hotspot,
                rule.allowed, created_at, updated_at
            ],
        )?;
        connection
            .query_row(
                "SELECT id, name, ssid, interface_name, is_hotspot, allowed, created_at, updated_at
                 FROM known_networks WHERE id=?1",
                [&id],
                known_network_from_row,
            )
            .map_err(Into::into)
    }

    pub fn delete_known_network(&self, id: &str) -> CoreResult<()> {
        let changed = self.lock()?.execute("DELETE FROM known_networks WHERE id=?1", [id])?;
        if changed == 0 {
            return Err(CoreError::NotFound(format!("Bekanntes Netzwerk {}", id)));
        }
        Ok(())
    }

    pub fn get_disk_usage(&self, library_dir: &Path, thumbnails_dir: &Path) -> CoreResult<DiskUsage> {
        let connection = self.lock()?;
        let (managed_bytes, linked_bytes, total_videos, watched_bytes): (i64, i64, i64, i64) = connection.query_row(
            "SELECT COALESCE(SUM(CASE WHEN is_managed_file=1 THEN file_size_bytes ELSE 0 END),0),
             COALESCE(SUM(CASE WHEN is_managed_file=0 THEN file_size_bytes ELSE 0 END),0), COUNT(*),
             COALESCE(SUM(CASE WHEN watched=1 THEN file_size_bytes ELSE 0 END),0) FROM videos",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
        drop(connection);
        Ok(DiskUsage {
            managed_bytes: managed_bytes.max(0) as u64,
            linked_bytes: linked_bytes.max(0) as u64,
            temp_bytes: directory_size(&library_dir.join(".tmp")),
            thumbnail_bytes: directory_size(thumbnails_dir),
            total_videos: total_videos.max(0) as u64,
            watched_bytes: watched_bytes.max(0) as u64,
        })
    }
}

#[derive(Debug, Clone)]
pub struct DeletedVideo {
    pub file_path: String,
    pub is_managed_file: bool,
    pub thumbnail_path: Option<String>,
}

pub fn default_settings() -> Settings {
    let library_dir = dirs::video_dir()
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_else(|| Path::new(".").to_path_buf())
                .join("Movies")
        })
        .join("TubeVault")
        .to_string_lossy()
        .into_owned();
    Settings {
        library_dir,
        cookie_source: CookieSource::Firefox,
        firefox_profile: None,
        cookies_txt_path: None,
        default_quality: QualityPreset::P1080,
        max_concurrent_downloads: 2,
        sponsorblock_enabled: false,
        theme: ThemeMode::System,
        ytdlp_path: binary_fallback("/opt/homebrew/bin/yt-dlp", "yt-dlp"),
        ffmpeg_path: binary_fallback("/opt/homebrew/bin/ffmpeg", "ffmpeg"),
        ffprobe_path: binary_fallback("/opt/homebrew/bin/ffprobe", "ffprobe"),
        network_policy_mode: NetworkPolicyMode::AllowAll,
        unknown_network_behavior: UnknownNetworkBehavior::Pause,
    }
}

fn validate_settings(settings: &Settings) -> CoreResult<()> {
    if settings.library_dir.trim().is_empty() {
        return Err(CoreError::InvalidInput("Mediathek-Ordner fehlt".into()));
    }
    if !(1..=16).contains(&settings.max_concurrent_downloads) {
        return Err(CoreError::InvalidInput(
            "Parallele Downloads müssen zwischen 1 und 16 liegen".into(),
        ));
    }
    Ok(())
}

fn settings_values(settings: &Settings) -> Vec<(&'static str, String)> {
    vec![
        ("library_dir", settings.library_dir.clone()),
        ("cookie_source", serde_json::to_string(&settings.cookie_source).unwrap_or_else(|_| "\"firefox\"".into())),
        ("firefox_profile", nullable_value(&settings.firefox_profile)),
        ("cookies_txt_path", nullable_value(&settings.cookies_txt_path)),
        ("default_quality", serde_json::to_string(&settings.default_quality).unwrap_or_else(|_| "\"p1080\"".into())),
        ("max_concurrent_downloads", settings.max_concurrent_downloads.to_string()),
        ("sponsorblock_enabled", settings.sponsorblock_enabled.to_string()),
        ("theme", serde_json::to_string(&settings.theme).unwrap_or_else(|_| "\"system\"".into())),
        ("ytdlp_path", settings.ytdlp_path.clone()),
        ("ffmpeg_path", settings.ffmpeg_path.clone()),
        ("ffprobe_path", settings.ffprobe_path.clone()),
        ("network_policy_mode", serde_json::to_string(&settings.network_policy_mode).unwrap_or_else(|_| "\"allowAll\"".into())),
        ("unknown_network_behavior", serde_json::to_string(&settings.unknown_network_behavior).unwrap_or_else(|_| "\"pause\"".into())),
    ]
}

fn nullable_value(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "None".into())
}

fn nullable_setting(value: Option<&str>) -> Option<String> {
    value.filter(|value| !value.is_empty() && *value != "None").map(str::to_string)
}

fn decode_setting<T: serde::de::DeserializeOwned>(value: Option<&str>, default: T, key: &str) -> CoreResult<T> {
    match value {
        Some(value) => serde_json::from_str(value)
            .map_err(|_| CoreError::InvalidInput(format!("Einstellung {} ist ungültig", key))),
        None => Ok(default),
    }
}

fn validate_collection_name(name: &str) -> CoreResult<String> {
    let name = name.trim();
    if name.is_empty() {
        Err(CoreError::InvalidInput("Sammlungsname darf nicht leer sein".into()))
    } else if name.chars().count() > 120 {
        Err(CoreError::InvalidInput("Sammlungsname ist zu lang".into()))
    } else {
        Ok(name.to_string())
    }
}

pub(crate) fn now() -> String {
    Utc::now().to_rfc3339()
}

pub(crate) fn enum_string<T: serde::Serialize>(value: T) -> CoreResult<String> {
    serde_json::to_value(value)?
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| CoreError::InvalidInput("Interner Enum-Wert ist ungültig".into()))
}

fn decode_enum<T: serde::de::DeserializeOwned>(value: String, _column: &'static str) -> rusqlite::Result<T> {
    let json = format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
    serde_json::from_str(&json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn video_from_row(row: &Row<'_>, library_dir: &Path, base_url: &str, token: &str) -> rusqlite::Result<Video> {
    let id: String = row.get("id")?;
    let thumbnail_path: Option<String> = row.get("thumbnail_path")?;
    let chapters_json: String = row.get("chapters_json")?;
    let stored_path: String = row.get("file_path")?;
    let is_managed_file: bool = row.get("is_managed_file")?;
    let resolved = resolve_video_path(library_dir, &stored_path, is_managed_file);
    let chapters = serde_json::from_str(&chapters_json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(18, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(Video {
        stream_url: media_url(base_url, &id, token),
        thumbnail_url: thumbnail_url(base_url, thumbnail_path.as_deref(), token),
        resolved_path: resolved.to_string_lossy().into_owned(),
        file_exists: resolved.is_file(),
        id,
        youtube_id: row.get("youtube_id")?,
        source_url: row.get("source_url")?,
        title: row.get("title")?,
        channel: row.get("channel")?,
        description: row.get("description")?,
        duration_sec: row.get("duration_sec")?,
        file_path: stored_path,
        is_managed_file,
        file_size_bytes: row.get::<_, i64>("file_size_bytes")?.max(0) as u64,
        width: row.get("width")?,
        height: row.get("height")?,
        fps: row.get("fps")?,
        video_codec: row.get("video_codec")?,
        audio_codec: row.get("audio_codec")?,
        media_type: decode_enum(row.get("media_type")?, "media_type")?,
        quality_label: row.get("quality_label")?,
        thumbnail_path,
        chapters,
        watch_position_sec: row.get("watch_position_sec")?,
        watched: row.get("watched")?,
        origin: decode_enum(row.get("origin")?, "origin")?,
        collection_ids: Vec::new(),
        created_at: row.get("created_at")?,
        last_watched_at: row.get("last_watched_at")?,
    })
}

fn insert_video_with_connection(connection: &Connection, video: &Video) -> CoreResult<()> {
    connection.execute(
        "INSERT INTO videos (id,youtube_id,source_url,title,channel,description,duration_sec,file_path,
         is_managed_file,file_size_bytes,width,height,fps,video_codec,audio_codec,media_type,quality_label,
         thumbnail_path,chapters_json,watch_position_sec,watched,origin,created_at,last_watched_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
        params![
            video.id, video.youtube_id, video.source_url, video.title, video.channel, video.description,
            video.duration_sec, video.file_path, video.is_managed_file, u64_to_i64(video.file_size_bytes),
            video.width, video.height, video.fps, video.video_codec, video.audio_codec,
            enum_string(video.media_type)?, video.quality_label, video.thumbnail_path,
            serde_json::to_string(&video.chapters)?, video.watch_position_sec, video.watched,
            enum_string(video.origin)?, video.created_at, video.last_watched_at
        ],
    )?;
    Ok(())
}

fn attach_video_collections(connection: &Connection, mut videos: Vec<Video>) -> CoreResult<Vec<Video>> {
    if videos.is_empty() {
        return Ok(videos);
    }
    let by_id: HashMap<String, usize> = videos
        .iter()
        .enumerate()
        .map(|(index, video)| (video.id.clone(), index))
        .collect();
    let ids: HashSet<String> = by_id.keys().cloned().collect();
    let mut statement = connection.prepare(
        "SELECT video_id, collection_id FROM video_collections ORDER BY collection_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (video_id, collection_id) = row?;
        if ids.contains(&video_id) {
            if let Some(index) = by_id.get(&video_id) {
                videos[*index].collection_ids.push(collection_id);
            }
        }
    }
    Ok(videos)
}

fn set_video_collections_with_connection(
    connection: &Connection,
    video_id: &str,
    collection_ids: &[String],
) -> CoreResult<()> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM videos WHERE id=?1)",
        [video_id],
        |row| row.get(0),
    )?;
    if !exists {
        return Err(CoreError::NotFound(format!("Video {}", video_id)));
    }
    let mut unique: Vec<&String> = collection_ids.iter().collect::<HashSet<_>>().into_iter().collect();
    unique.sort();
    for id in &unique {
        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM collections WHERE id=?1)",
            [id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(CoreError::NotFound(format!("Sammlung {}", id)));
        }
    }
    connection.execute("DELETE FROM video_collections WHERE video_id=?1", [video_id])?;
    for collection_id in unique {
        connection.execute(
            "INSERT INTO video_collections (video_id, collection_id) VALUES (?1, ?2)",
            params![video_id, collection_id],
        )?;
    }
    Ok(())
}

fn known_network_from_row(row: &Row<'_>) -> rusqlite::Result<KnownNetworkRule> {
    Ok(KnownNetworkRule {
        id: row.get("id")?,
        name: row.get("name")?,
        ssid: row.get("ssid")?,
        interface_name: row.get("interface_name")?,
        is_hotspot: row.get("is_hotspot")?,
        allowed: row.get("allowed")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

fn download_from_row(row: &Row<'_>, base_url: &str, token: &str) -> rusqlite::Result<DownloadJob> {
    let local_thumbnail_path: Option<String> = row.get("local_thumbnail_path")?;
    let chapters_json: String = row.get("chapters_json")?;
    let collection_ids_json: String = row.get("collection_ids_json")?;
    Ok(DownloadJob {
        id: row.get("id")?,
        url: row.get("url")?,
        youtube_id: row.get("youtube_id")?,
        title: row.get("title")?,
        channel: row.get("channel")?,
        local_thumbnail_path: local_thumbnail_path.clone(),
        // Only expose locally cached thumbnails so Offline Mode never triggers passive HTTP fetches.
        thumbnail_url: thumbnail_url(base_url, local_thumbnail_path.as_deref(), token),
        format_selector: row.get("format_selector")?,
        quality_label: row.get("quality_label")?,
        media_type: decode_enum(row.get("media_type")?, "media_type")?,
        keep_original_codec: row.get("keep_original_codec")?,
        include_sponsorblock: row.get("include_sponsorblock")?,
        needs_transcode: row.get("needs_transcode")?,
        temp_dir: row.get("temp_dir")?,
        status: decode_enum(row.get("status")?, "status")?,
        progress_pct: row.get("progress_pct")?,
        speed_bytes_per_sec: row.get("speed_bytes_per_sec")?,
        eta_sec: row.get("eta_sec")?,
        downloaded_bytes: row.get::<_, i64>("downloaded_bytes")?.max(0) as u64,
        total_bytes: row.get("total_bytes")?,
        error_message: row.get("error_message")?,
        video_id: row.get("video_id")?,
        chapters: serde_json::from_str(&chapters_json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(22, rusqlite::types::Type::Text, Box::new(error))
        })?,
        collection_ids: serde_json::from_str(&collection_ids_json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(23, rusqlite::types::Type::Text, Box::new(error))
        })?,
        pause_reason: row.get::<_, Option<String>>("pause_reason")?
            .map(|value| decode_enum(value, "pause_reason"))
            .transpose()?,
        manual_override: row.get("manual_override")?,
        retry_count: row.get::<_, i64>("retry_count")?.max(0) as u32,
        next_retry_at: row.get("next_retry_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

pub(crate) fn media_url(base_url: &str, id: &str, token: &str) -> String {
    format!("{}/media/{}?token={}", base_url.trim_end_matches('/'), id, token)
}

pub(crate) fn thumbnail_url(base_url: &str, path: Option<&str>, token: &str) -> Option<String> {
    let filename = Path::new(path?).file_name()?.to_str()?;
    Some(format!(
        "{}/thumbnails/{}?token={}",
        base_url.trim_end_matches('/'),
        filename,
        token
    ))
}

fn escape_like(input: &str) -> String {
    input.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn u64_to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let Ok(kind) = entry.file_type() else { return 0 };
            if kind.is_dir() {
                directory_size(&entry.path())
            } else if kind.is_file() {
                entry.metadata().map(|metadata| metadata.len()).unwrap_or(0)
            } else {
                0
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_video(id: &str, youtube_id: Option<&str>) -> Video {
        Video {
            id: id.into(),
            youtube_id: youtube_id.map(str::to_string),
            source_url: None,
            title: format!("Titel {}", id),
            channel: "Kanal".into(),
            description: String::new(),
            duration_sec: 100.0,
            file_path: format!("Kanal/{}.mp4", id),
            resolved_path: String::new(),
            file_exists: false,
            is_managed_file: true,
            file_size_bytes: 1000,
            width: Some(1920),
            height: Some(1080),
            fps: Some(30.0),
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            media_type: MediaType::Video,
            quality_label: "1080p".into(),
            thumbnail_path: Some(format!("/tmp/{}.jpg", id)),
            thumbnail_url: None,
            stream_url: String::new(),
            chapters: vec![Chapter { title: "Intro".into(), start_sec: 0.0, end_sec: 10.0 }],
            watch_position_sec: 0.0,
            watched: false,
            origin: VideoOrigin::Downloaded,
            collection_ids: vec![],
            created_at: now(),
            last_watched_at: None,
        }
    }

    fn query(filter: LibraryFilter) -> ListVideosQuery {
        ListVideosQuery { search: None, filter, sort: LibrarySort::Newest, collection_id: None }
    }

    #[test]
    fn migrates_and_initializes_settings() {
        let temp_dir = tempfile::tempdir().unwrap();
        let db = Db::open(&temp_dir.path().join("test.sqlite")).unwrap();
        let settings = db.get_settings().unwrap();
        assert_eq!(settings.default_quality, QualityPreset::P1080);
        assert_eq!(settings.cookie_source, CookieSource::Firefox);
        assert_eq!(settings.max_concurrent_downloads, 2);
        let pragmas = db.lock().unwrap();
        assert_eq!(pragmas.pragma_query_value(None, "foreign_keys", |row| row.get::<_, i64>(0)).unwrap(), 1);
        assert_eq!(pragmas.pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0)).unwrap(), "wal");
    }

    #[test]
    fn videos_allow_duplicate_youtube_ids_and_persist_local_urls() {
        let db = Db::open_in_memory().unwrap();
        db.insert_video(&sample_video("one", Some("dQw4w9WgXcQ"))).unwrap();
        let mut second = sample_video("two", Some("dQw4w9WgXcQ"));
        second.media_type = MediaType::Audio;
        db.insert_video(&second).unwrap();
        let videos = db.find_videos_by_youtube_id("dQw4w9WgXcQ", Path::new("/library"), "http://127.0.0.1:1", "secret").unwrap();
        assert_eq!(videos.len(), 2);
        assert_eq!(videos[0].stream_url, "http://127.0.0.1:1/media/two?token=secret");
        assert_eq!(videos[0].thumbnail_url.as_deref(), Some("http://127.0.0.1:1/thumbnails/two.jpg?token=secret"));
        assert_eq!(videos[0].chapters.len(), 1);
    }

    #[test]
    fn search_filters_sort_and_watch_progress_work() {
        let db = Db::open_in_memory().unwrap();
        db.insert_video(&sample_video("one", None)).unwrap();
        db.insert_video(&sample_video("two", None)).unwrap();
        db.update_watch_progress("one", 90.0).unwrap();
        db.update_watch_progress("two", 50.0).unwrap();
        assert_eq!(db.list_videos(&query(LibraryFilter::Watched), Path::new("/l"), "", "").unwrap().len(), 1);
        assert_eq!(db.list_videos(&query(LibraryFilter::InProgress), Path::new("/l"), "", "").unwrap()[0].id, "two");
        assert_eq!(db.list_videos(&query(LibraryFilter::Unwatched), Path::new("/l"), "", "").unwrap().len(), 0);
        let watched = db.list_watched_for_cleanup(Path::new("/l"), "", "").unwrap();
        assert_eq!(watched[0].id, "one");
        db.set_video_watched("two", true).unwrap();
        assert!(db.get_video("two", Path::new("/l"), "", "").unwrap().last_watched_at.is_some());
        let mut search = query(LibraryFilter::All);
        search.search = Some("TITEL ONE".into());
        assert_eq!(db.list_videos(&search, Path::new("/l"), "", "").unwrap().len(), 1);
        search.search = Some("100%".into());
        assert!(db.list_videos(&search, Path::new("/l"), "", "").unwrap().is_empty());
    }

    #[test]
    fn cleanup_is_sorted_by_descending_size() {
        let db = Db::open_in_memory().unwrap();
        for (id, size) in [("small", 10), ("large", 9999), ("medium", 500)] {
            let mut video = sample_video(id, None);
            video.file_size_bytes = size;
            video.watched = true;
            db.insert_video(&video).unwrap();
        }
        let videos = db.list_watched_for_cleanup(Path::new("/l"), "", "").unwrap();
        assert_eq!(videos.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["large", "medium", "small"]);
    }

    #[test]
    fn collections_and_cascades_work() {
        let db = Db::open_in_memory().unwrap();
        let collection = db.create_collection(" Reisen ").unwrap();
        assert_eq!(collection.name, "Reisen");
        db.insert_video(&sample_video("one", None)).unwrap();
        db.set_video_collections("one", &[collection.id.clone()]).unwrap();
        assert_eq!(db.get_video("one", Path::new("/l"), "", "").unwrap().collection_ids, [collection.id.clone()]);
        assert_eq!(db.list_collections().unwrap()[0].video_count, 1);
        db.rename_collection(&collection.id, "Urlaub").unwrap();
        assert!(db.create_collection("Urlaub").is_err());
        let filtered = db.list_videos(&ListVideosQuery { search: None, filter: LibraryFilter::All, sort: LibrarySort::Title, collection_id: Some(collection.id.clone()) }, Path::new("/l"), "", "").unwrap();
        assert_eq!(filtered.len(), 1);
        db.delete_collection(&collection.id).unwrap();
        assert!(db.get_video("one", Path::new("/l"), "", "").unwrap().collection_ids.is_empty());
    }

    #[test]
    fn downloads_crud_and_offline_thumbnails_work() {
        let db = Db::open_in_memory().unwrap();
        let mut job = DownloadJob {
            id: "job".into(), url: "https://youtu.be/dQw4w9WgXcQ".into(), youtube_id: None,
            title: "Titel".into(), channel: "Kanal".into(), local_thumbnail_path: Some("/tmp/job.jpg".into()),
            thumbnail_url: Some("https://img.test/x".into()), format_selector: "best".into(), quality_label: "HD".into(),
            media_type: MediaType::Video, keep_original_codec: false, include_sponsorblock: true,
            needs_transcode: false, temp_dir: "/tmp/job".into(), status: DownloadStatus::Queued,
            progress_pct: 0.0, speed_bytes_per_sec: None, eta_sec: None, downloaded_bytes: 0, total_bytes: None,
            error_message: None, video_id: None, chapters: vec![], collection_ids: vec![],
            pause_reason: None, manual_override: false, retry_count: 0, next_retry_at: None,
            created_at: now(), updated_at: now(),
        };
        db.insert_download(&job).unwrap();
        let stored = db.get_download("job", "http://localhost", "token").unwrap();
        assert_eq!(stored.thumbnail_url.as_deref(), Some("http://localhost/thumbnails/job.jpg?token=token"));
        let progress = DownloadProgressEvent { id: "job".into(), status: DownloadStatus::Downloading, progress_pct: 50.0, speed_bytes_per_sec: Some(10), eta_sec: Some(5), downloaded_bytes: 50, total_bytes: Some(100) };
        db.update_progress("job", &progress).unwrap();
        assert_eq!(db.get_download("job", "", "").unwrap().progress_pct, 50.0);
        db.update_status("job", DownloadStatus::Completed, None, Some("video")).unwrap();
        assert_eq!(db.pending_downloads("", "").unwrap().len(), 0);
        assert_eq!(db.clear_finished().unwrap(), 1);
        job.status = DownloadStatus::Failed;
        db.insert_download(&job).unwrap();
        assert_eq!(db.clear_finished().unwrap(), 0);
    }

    #[test]
    fn disk_usage_counts_database_and_real_cache_files() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path().join("library");
        let thumbnails = directory.path().join("thumbnails");
        std::fs::create_dir_all(library.join(".tmp/job")).unwrap();
        std::fs::create_dir_all(&thumbnails).unwrap();
        std::fs::write(library.join(".tmp/job/part"), vec![0; 25]).unwrap();
        std::fs::write(thumbnails.join("video.jpg"), vec![0; 12]).unwrap();
        let db = Db::open_in_memory().unwrap();
        let mut managed = sample_video("managed", None);
        managed.file_size_bytes = 100;
        managed.watched = true;
        db.insert_video(&managed).unwrap();
        let mut linked = sample_video("linked", None);
        linked.is_managed_file = false;
        linked.file_path = "/outside/file.mp4".into();
        linked.file_size_bytes = 75;
        db.insert_video(&linked).unwrap();
        let usage = db.get_disk_usage(&library, &thumbnails).unwrap();
        assert_eq!(usage.managed_bytes, 100);
        assert_eq!(usage.linked_bytes, 75);
        assert_eq!(usage.temp_bytes, 25);
        assert_eq!(usage.thumbnail_bytes, 12);
        assert_eq!(usage.total_videos, 2);
        assert_eq!(usage.watched_bytes, 100);
        assert!(PathBuf::from(&managed.file_path).is_relative());
    }
}
