use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Datenbankfehler: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("E/A-Fehler: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON-Fehler: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Ungültige Eingabe: {0}")]
    InvalidInput(String),

    #[error("Nicht gefunden: {0}")]
    NotFound(String),

    #[error("Externes Tool fehlgeschlagen: {0}")]
    ExternalTool(String),

    #[error("macOS Festplattenvollzugriff erforderlich: {0}")]
    PermissionDenied(String),

    #[error("Netzwerkfehler: {0}")]
    Network(String),
}

impl From<CoreError> for String {
    fn from(err: CoreError) -> Self {
        err.to_string()
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
