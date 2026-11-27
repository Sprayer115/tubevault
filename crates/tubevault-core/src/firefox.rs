use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};

use crate::error::{CoreError, CoreResult};
use crate::models::{BrowserCookie, FirefoxAccessStatus, FirefoxProfile};

pub fn default_firefox_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Library/Application Support/Firefox")
}

#[derive(Debug, Default)]
struct ProfileSection {
    name: String,
    path: String,
    relative: bool,
    default: bool,
}

pub fn read_profiles_from_dir(base_dir: &Path) -> CoreResult<Vec<FirefoxProfile>> {
    let ini_path = base_dir.join("profiles.ini");
    let ini = std::fs::read_to_string(&ini_path).map_err(|error| map_io_error(&ini_path, error))?;
    let mut current_section = String::new();
    let mut profiles: Vec<ProfileSection> = Vec::new();
    let mut install_defaults = Vec::new();
    for raw_line in ini.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
            current_section = section.trim().to_string();
            if current_section.starts_with("Profile") {
                profiles.push(ProfileSection {
                    relative: true,
                    ..ProfileSection::default()
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim();
        let value = value.trim();
        if current_section.starts_with("Profile") {
            if let Some(profile) = profiles.last_mut() {
                match key {
                    "Name" => profile.name = value.into(),
                    "Path" => profile.path = value.into(),
                    "IsRelative" => profile.relative = value != "0",
                    "Default" => profile.default = value == "1",
                    _ => {}
                }
            }
        } else if current_section.starts_with("Install") && key == "Default" {
            install_defaults.push(value.to_string());
        }
    }
    // Firefox' install-specific default (installs.ini / [Install…]) is the profile the browser really
    // opens. A legacy `Default=1` on another [ProfileN] section may point at an unused empty profile.
    let install_default_matches = profiles
        .iter()
        .any(|profile| install_defaults.contains(&profile.path));
    Ok(profiles
        .into_iter()
        .filter(|profile| !profile.path.is_empty())
        .map(|profile| {
            let raw_path = PathBuf::from(&profile.path);
            let resolved = if profile.relative && !raw_path.is_absolute() {
                base_dir.join(raw_path)
            } else {
                raw_path
            };
            let name = if profile.name.is_empty() {
                resolved
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Firefox-Profil")
                    .to_string()
            } else {
                profile.name
            };
            FirefoxProfile {
                name,
                path: resolved.to_string_lossy().into_owned(),
                is_default: if install_default_matches {
                    install_defaults.contains(&profile.path)
                } else {
                    profile.default
                },
            }
        })
        .collect())
}

pub fn read_firefox_youtube_cookies(profile_override: Option<&str>) -> CoreResult<Vec<BrowserCookie>> {
    read_cookies_from_dir(&default_firefox_dir(), profile_override)
}

pub fn read_cookies_from_dir(base_dir: &Path, profile_override: Option<&str>) -> CoreResult<Vec<BrowserCookie>> {
    let profiles = read_profiles_from_dir(base_dir)?;
    let selected = select_profile(&profiles, profile_override)?;
    read_cookies_from_profile_dir(Path::new(&selected.path))
}

pub fn resolve_profile_path_from_dir(base_dir: &Path, profile_override: &str) -> Option<String> {
    let profiles = read_profiles_from_dir(base_dir).ok()?;
    select_profile(&profiles, Some(profile_override))
        .ok()
        .map(|profile| profile.path.clone())
}

fn select_profile<'a>(profiles: &'a [FirefoxProfile], override_name: Option<&str>) -> CoreResult<&'a FirefoxProfile> {
    if let Some(override_name) = override_name.filter(|name| !name.is_empty()) {
        return profiles
            .iter()
            .find(|profile| {
                profile.path == override_name
                    || profile.name == override_name
                    || Path::new(&profile.path).file_name().and_then(|name| name.to_str()) == Some(override_name)
            })
            .ok_or_else(|| CoreError::NotFound(format!("Firefox-Profil {}", override_name)));
    }
    // Prefer the default profile, but never settle on one that has no cookie database at all.
    let has_cookies = |profile: &&FirefoxProfile| Path::new(&profile.path).join("cookies.sqlite").is_file();
    profiles
        .iter()
        .filter(|profile| profile.is_default)
        .find(has_cookies)
        .or_else(|| profiles.iter().find(has_cookies))
        .or_else(|| profiles.iter().find(|profile| profile.is_default))
        .or_else(|| profiles.first())
        .ok_or_else(|| CoreError::NotFound("Kein Firefox-Profil gefunden".into()))
}

pub fn read_cookies_from_profile_dir(profile_dir: &Path) -> CoreResult<Vec<BrowserCookie>> {
    let source = profile_dir.join("cookies.sqlite");
    // Open explicitly so macOS TCC denials are not converted into generic copy errors.
    std::fs::File::open(&source).map_err(|error| map_io_error(&source, error))?;
    let temporary = tempfile::tempdir()?;
    let copied = temporary.path().join("cookies.sqlite");
    std::fs::copy(&source, &copied).map_err(|error| map_io_error(&source, error))?;
    for suffix in ["-wal", "-shm"] {
        let source_sidecar = PathBuf::from(format!("{}{}", source.display(), suffix));
        let target_sidecar = PathBuf::from(format!("{}{}", copied.display(), suffix));
        match std::fs::copy(&source_sidecar, &target_sidecar) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(map_io_error(&source_sidecar, error)),
        }
    }
    let cookies = {
        let connection = Connection::open_with_flags(
            &copied,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let has_origin_attributes = {
            let mut pragma = connection.prepare("PRAGMA table_info(moz_cookies)")?;
            let cols = pragma.query_map([], |row| row.get::<_, String>(1))?;
            let found = cols.filter_map(Result::ok).any(|name| name == "originAttributes");
            found
        };
        let query = if has_origin_attributes {
            "SELECT host, path, name, value, isSecure, isHttpOnly, expiry FROM moz_cookies
             WHERE (originAttributes = '' OR originAttributes IS NULL)
               AND (host IN ('youtube.com', '.youtube.com', 'google.com', '.google.com', 'youtu.be', '.youtu.be')
                    OR host LIKE '%.youtube.com'
                    OR host LIKE '%.google.com'
                    OR host LIKE '%.youtu.be')"
        } else {
            "SELECT host, path, name, value, isSecure, isHttpOnly, expiry FROM moz_cookies
             WHERE host IN ('youtube.com', '.youtube.com', 'google.com', '.google.com', 'youtu.be', '.youtu.be')
                OR host LIKE '%.youtube.com'
                OR host LIKE '%.google.com'
                OR host LIKE '%.youtu.be'"
        };
        let mut statement = connection.prepare(query)?;
        let rows = statement.query_map([], |row| {
            Ok(BrowserCookie {
                host: row.get(0)?,
                path: row.get(1)?,
                name: row.get(2)?,
                value: row.get(3)?,
                is_secure: row.get(4)?,
                is_http_only: row.get(5)?,
                expiry_epoch: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    // Connection and statement are dropped before TempDir securely cleans up all copied files.
    drop(temporary);
    Ok(cookies)
}

pub fn check_firefox_access(profile_override: Option<&str>) -> FirefoxAccessStatus {
    check_firefox_access_from_dir(&default_firefox_dir(), profile_override)
}

pub fn check_firefox_access_from_dir(base_dir: &Path, profile_override: Option<&str>) -> FirefoxAccessStatus {
    let profiles = match read_profiles_from_dir(base_dir) {
        Ok(profiles) => profiles,
        Err(error) => return access_error(error),
    };
    let selected = match select_profile(&profiles, profile_override) {
        Ok(profile) => Some(profile.path.clone()),
        Err(error) => return access_error(error),
    };
    match selected
        .as_deref()
        .map(Path::new)
        .map(read_cookies_from_profile_dir)
    {
        Some(Ok(cookies)) => FirefoxAccessStatus::Ok {
            profiles,
            selected_profile: selected,
            cookie_count: cookies.len(),
        },
        Some(Err(error)) => access_error(error),
        None => FirefoxAccessStatus::NotInstalled { message: "Firefox wurde nicht gefunden".into() },
    }
}

fn access_error(error: CoreError) -> FirefoxAccessStatus {
    match error {
        CoreError::PermissionDenied(message) => FirefoxAccessStatus::PermissionDenied { message },
        CoreError::NotFound(message) => FirefoxAccessStatus::NotInstalled { message },
        other => FirefoxAccessStatus::Error { message: other.to_string() },
    }
}

fn map_io_error(path: &Path, error: std::io::Error) -> CoreError {
    if error.kind() == std::io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(1) {
        CoreError::PermissionDenied(format!(
            "{}: Bitte Festplattenvollzugriff erlauben oder cookies.txt verwenden",
            path.display()
        ))
    } else if error.kind() == std::io::ErrorKind::NotFound {
        CoreError::NotFound(format!("Firefox-Daten nicht gefunden: {}", path.display()))
    } else {
        CoreError::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_profiles_and_install_defaults() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("profiles.ini"),
            "[General]\nStartWithLastProfile=1\n\n[Profile0]\nName=Arbeit\nPath=Profiles/work\nIsRelative=1\n\n[Profile1]\nName=Privat\nPath=Profiles/personal\nIsRelative=1\nDefault=0\n\n[InstallABC]\nDefault=Profiles/personal\n",
        )
        .unwrap();
        let profiles = read_profiles_from_dir(directory.path()).unwrap();
        assert_eq!(profiles.len(), 2);
        assert_eq!(profiles[0].name, "Arbeit");
        assert_eq!(profiles[0].path, directory.path().join("Profiles/work").to_string_lossy());
        assert!(!profiles[0].is_default);
        assert!(profiles[1].is_default);
        assert_eq!(select_profile(&profiles, None).unwrap().name, "Privat");
        assert_eq!(select_profile(&profiles, Some("work")).unwrap().name, "Arbeit");
    }

    #[test]
    #[ignore = "reads the real local Firefox profile"]
    fn real_local_profile_yields_login_cookies() {
        let cookies = read_firefox_youtube_cookies(None).unwrap();
        assert!(cookies.iter().any(|c| c.name == "SID"), "{} cookies, no SID", cookies.len());
    }

    #[test]
    fn profile_without_cookie_database_is_skipped() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(directory.path().join("Profiles/empty")).unwrap();
        std::fs::create_dir_all(directory.path().join("Profiles/real")).unwrap();
        std::fs::write(directory.path().join("Profiles/real/cookies.sqlite"), "").unwrap();
        std::fs::write(
            directory.path().join("profiles.ini"),
            "[Profile0]\nName=empty\nPath=Profiles/empty\nIsRelative=1\nDefault=1\n\n[Profile1]\nName=real\nPath=Profiles/real\nIsRelative=1\n",
        )
        .unwrap();
        let profiles = read_profiles_from_dir(directory.path()).unwrap();
        assert_eq!(select_profile(&profiles, None).unwrap().name, "real");
    }

    #[test]
    fn install_default_wins_over_legacy_default_flag() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("profiles.ini"),
            "[Profile1]\nName=default\nIsRelative=1\nPath=Profiles/x.default\nDefault=1\n\n[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/y.default-release\n\n[General]\nVersion=2\n\n[Install2656FF1E876E9973]\nDefault=Profiles/y.default-release\nLocked=1\n",
        )
        .unwrap();
        let profiles = read_profiles_from_dir(directory.path()).unwrap();
        assert_eq!(select_profile(&profiles, None).unwrap().name, "default-release");
    }

    #[test]
    fn reads_matching_cookies_from_a_temporary_copy() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("profile");
        std::fs::create_dir(&profile).unwrap();
        let database = profile.join("cookies.sqlite");
        let connection = Connection::open(&database).unwrap();
        connection.execute_batch(
            "CREATE TABLE moz_cookies (host TEXT, path TEXT, name TEXT, value TEXT, isSecure INTEGER, isHttpOnly INTEGER, expiry INTEGER);
             INSERT INTO moz_cookies VALUES ('.youtube.com','/','SID','secret',1,1,2000000000);
             INSERT INTO moz_cookies VALUES ('.google.com','/','HSID','google-secret',1,0,NULL);
             INSERT INTO moz_cookies VALUES ('evil-youtube.com','/','EVIL','no',1,0,NULL);
             INSERT INTO moz_cookies VALUES ('youtube.com.attacker.tld','/','EVIL2','no',1,0,NULL);
             INSERT INTO moz_cookies VALUES ('example.com','/','other','never',0,0,NULL);",
        ).unwrap();
        drop(connection);
        let cookies = read_cookies_from_profile_dir(&profile).unwrap();
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies[0].name, "SID");
        assert_eq!(cookies[0].value, "secret");
        assert!(cookies[0].is_secure);
        assert_eq!(cookies[0].expiry_epoch, Some(2_000_000_000));
        assert!(database.exists(), "Die Originaldatenbank bleibt unangetastet");
        std::fs::write(
            directory.path().join("profiles.ini"),
            "[Profile0]\nName=Test\nPath=profile\nIsRelative=1\nDefault=1\n",
        ).unwrap();
        assert_eq!(read_cookies_from_dir(directory.path(), None).unwrap().len(), 2);
        match check_firefox_access_from_dir(directory.path(), None) {
            FirefoxAccessStatus::Ok { cookie_count, selected_profile, .. } => {
                assert_eq!(cookie_count, 2);
                assert_eq!(selected_profile, Some(profile.to_string_lossy().into_owned()));
            }
            other => panic!("Unerwarteter Status: {:?}", other),
        }
    }

    #[test]
    fn skips_partitioned_cookies_when_origin_attributes_present() {
        let directory = tempfile::tempdir().unwrap();
        let profile = directory.path().join("profile");
        std::fs::create_dir_all(&profile).unwrap();
        let database = profile.join("cookies.sqlite");
        let connection = Connection::open(&database).unwrap();
        connection.execute_batch(
            "CREATE TABLE moz_cookies (host TEXT, path TEXT, name TEXT, value TEXT, isSecure INTEGER, isHttpOnly INTEGER, expiry INTEGER, originAttributes TEXT);
             INSERT INTO moz_cookies VALUES ('.youtube.com','/','PREF','first-party',1,0,1816751326344,'');
             INSERT INTO moz_cookies VALUES ('.youtube.com','/','PREF','partitioned',1,0,1816751326344,'^partitionKey=%28https%2Creddit.com%29');",
        ).unwrap();
        drop(connection);
        let cookies = read_cookies_from_profile_dir(&profile).unwrap();
        assert_eq!(cookies.len(), 1);
        assert_eq!(cookies[0].value, "first-party");
    }

    #[test]
    fn maps_permission_denied_and_missing_installations() {
        let error = map_io_error(Path::new("cookies.sqlite"), std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(matches!(error, CoreError::PermissionDenied(_)));
        let error = map_io_error(Path::new("profiles.ini"), std::io::Error::from(std::io::ErrorKind::NotFound));
        assert!(matches!(access_error(error), FirefoxAccessStatus::NotInstalled { .. }));
        let directory = tempfile::tempdir().unwrap();
        assert!(matches!(check_firefox_access_from_dir(directory.path(), None), FirefoxAccessStatus::NotInstalled { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn actual_directory_permission_errors_are_structured() {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata("/proc/self").is_ok() && unsafe { libc_geteuid_for_test() } == 0 {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let ini = directory.path().join("profiles.ini");
        std::fs::write(&ini, "[Profile0]\nPath=x\n").unwrap();
        let mut permissions = std::fs::metadata(directory.path()).unwrap().permissions();
        permissions.set_mode(0o000);
        std::fs::set_permissions(directory.path(), permissions).unwrap();
        let result = read_profiles_from_dir(directory.path());
        let mut permissions = std::fs::metadata(directory.path()).unwrap().permissions();
        permissions.set_mode(0o700);
        std::fs::set_permissions(directory.path(), permissions).unwrap();
        if !cfg!(target_os = "macos") && result.is_ok() {
            return;
        }
        assert!(matches!(result, Err(CoreError::PermissionDenied(_))));
    }

    #[cfg(unix)]
    unsafe fn libc_geteuid_for_test() -> u32 {
        unsafe extern "C" { fn geteuid() -> u32; }
        // SAFETY: geteuid has no arguments, no memory access, and is always available on Unix.
        unsafe { geteuid() }
    }
}
