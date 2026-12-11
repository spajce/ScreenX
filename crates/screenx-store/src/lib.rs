use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub use screenx_core::CaptureId;
use screenx_core::{Result, ScreenxError};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS capture (
    id              TEXT PRIMARY KEY,
    kind            TEXT NOT NULL CHECK (kind IN ('image', 'video', 'gif')),
    mode            TEXT NOT NULL,
    width           INTEGER NOT NULL,
    height          INTEGER NOT NULL,
    format          TEXT NOT NULL,
    file_path       TEXT NOT NULL,
    thumb_path      TEXT,
    app_name        TEXT,
    monitor         TEXT,
    bytes           INTEGER NOT NULL DEFAULT 0,
    created_at      INTEGER NOT NULL,
    deleted_at      INTEGER,
    annotation_json TEXT,
    search_text     TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS capture_created ON capture (created_at DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS capture_fts USING fts5(
    search_text,
    content = 'capture',
    content_rowid = 'rowid'
);

CREATE TRIGGER IF NOT EXISTS capture_ai AFTER INSERT ON capture BEGIN
    INSERT INTO capture_fts (rowid, search_text) VALUES (new.rowid, new.search_text);
END;

CREATE TRIGGER IF NOT EXISTS capture_ad AFTER DELETE ON capture BEGIN
    INSERT INTO capture_fts (capture_fts, rowid, search_text)
    VALUES ('delete', old.rowid, old.search_text);
END;

CREATE TRIGGER IF NOT EXISTS capture_au AFTER UPDATE OF search_text ON capture BEGIN
    INSERT INTO capture_fts (capture_fts, rowid, search_text)
    VALUES ('delete', old.rowid, old.search_text);
    INSERT INTO capture_fts (rowid, search_text) VALUES (new.rowid, new.search_text);
END;

CREATE TABLE IF NOT EXISTS asset (
    id         TEXT PRIMARY KEY,
    capture_id TEXT NOT NULL REFERENCES capture (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    path       TEXT NOT NULL,
    bytes      INTEGER NOT NULL DEFAULT 0
);
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureKind {
    Image,
    Video,
    Gif,
}

impl CaptureKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Gif => "gif",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "image" => Ok(Self::Image),
            "video" => Ok(Self::Video),
            "gif" => Ok(Self::Gif),
            other => Err(ScreenxError::Storage(format!(
                "unknown capture kind {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptureMode {
    Region,
    Window,
    Monitor,
    Fullscreen,
    Scrolling,
}

impl CaptureMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Region => "region",
            Self::Window => "window",
            Self::Monitor => "monitor",
            Self::Fullscreen => "fullscreen",
            Self::Scrolling => "scrolling",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "region" => Ok(Self::Region),
            "window" => Ok(Self::Window),
            "monitor" => Ok(Self::Monitor),
            "fullscreen" => Ok(Self::Fullscreen),
            "scrolling" => Ok(Self::Scrolling),
            other => Err(ScreenxError::Storage(format!(
                "unknown capture mode {other}"
            ))),
        }
    }
}

/// A history row shaped for the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureSummary {
    pub id: String,
    pub kind: CaptureKind,
    pub mode: CaptureMode,
    pub width: u32,
    pub height: u32,
    pub format: String,
    #[serde(rename = "filePath")]
    pub file_path: String,
    #[serde(rename = "thumbPath")]
    pub thumb_path: Option<String>,
    #[serde(rename = "appName")]
    pub app_name: Option<String>,
    pub monitor: Option<String>,
    pub bytes: u64,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
}

/// Values supplied when a capture is committed. The id and timestamp are
/// assigned by the store.
#[derive(Debug, Clone)]
pub struct NewCapture {
    pub kind: CaptureKind,
    pub mode: CaptureMode,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub file_path: String,
    pub thumb_path: Option<String>,
    pub app_name: Option<String>,
    pub monitor: Option<String>,
    pub bytes: u64,
    pub annotation_json: Option<String>,
}

pub struct HistoryStore {
    connection: Mutex<Connection>,
}

impl std::fmt::Debug for HistoryStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryStore").finish_non_exhaustive()
    }
}

impl HistoryStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| ScreenxError::Storage(error.to_string()))?;
        }
        let connection =
            Connection::open(path).map_err(|error| ScreenxError::Storage(error.to_string()))?;
        Self::initialize(connection)
    }

    pub fn open_in_memory() -> Result<Self> {
        let connection = Connection::open_in_memory()
            .map_err(|error| ScreenxError::Storage(error.to_string()))?;
        Self::initialize(connection)
    }

    fn initialize(connection: Connection) -> Result<Self> {
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;\n\
                 PRAGMA synchronous = NORMAL;\n\
                 PRAGMA foreign_keys = ON;",
            )
            .map_err(|error| ScreenxError::Storage(error.to_string()))?;
        connection
            .execute_batch(SCHEMA)
            .map_err(|error| ScreenxError::Storage(error.to_string()))?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn connection(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| ScreenxError::Storage("history store lock is poisoned".into()))
    }

    pub fn insert(&self, draft: &NewCapture) -> Result<CaptureSummary> {
        let id = CaptureId::new();
        let created_at = now_millis();
        let search_text = search_text(draft, created_at);

        let connection = self.connection()?;
        connection
            .execute(
                "INSERT INTO capture (
                    id, kind, mode, width, height, format, file_path, thumb_path,
                    app_name, monitor, bytes, created_at, annotation_json, search_text
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                params![
                    id.as_str(),
                    draft.kind.as_str(),
                    draft.mode.as_str(),
                    i64::from(draft.width),
                    i64::from(draft.height),
                    draft.format.as_str(),
                    draft.file_path.as_str(),
                    draft.thumb_path.as_deref(),
                    draft.app_name.as_deref(),
                    draft.monitor.as_deref(),
                    i64::try_from(draft.bytes).unwrap_or(i64::MAX),
                    created_at,
                    draft.annotation_json.as_deref(),
                    search_text,
                ],
            )
            .map_err(sql_error)?;

        Ok(CaptureSummary {
            id: id.as_str().to_string(),
            kind: draft.kind,
            mode: draft.mode,
            width: draft.width,
            height: draft.height,
            format: draft.format.clone(),
            file_path: draft.file_path.clone(),
            thumb_path: draft.thumb_path.clone(),
            app_name: draft.app_name.clone(),
            monitor: draft.monitor.clone(),
            bytes: draft.bytes,
            created_at,
        })
    }

    /// Newest first. An empty query lists everything; otherwise the query is
    /// tokenized and matched as an AND over FTS terms.
    pub fn list(&self, query: &str, limit: u32) -> Result<Vec<CaptureSummary>> {
        let limit = limit.clamp(1, 500);
        let connection = self.connection()?;
        let mut rows = Vec::new();

        if let Some(fts) = fts_query(query) {
            let mut statement = connection
                .prepare(
                    "SELECT c.id, c.kind, c.mode, c.width, c.height, c.format, c.file_path,
                            c.thumb_path, c.app_name, c.monitor, c.bytes, c.created_at
                     FROM capture c
                     WHERE c.deleted_at IS NULL
                       AND c.rowid IN (SELECT rowid FROM capture_fts WHERE search_text MATCH ?1)
                     ORDER BY c.created_at DESC
                     LIMIT ?2",
                )
                .map_err(sql_error)?;
            let mapped = statement
                .query_map(params![fts, i64::from(limit)], row_to_summary)
                .map_err(sql_error)?;
            for row in mapped {
                rows.push(row.map_err(sql_error)?);
            }
        } else {
            let mut statement = connection
                .prepare(
                    "SELECT id, kind, mode, width, height, format, file_path, thumb_path,
                            app_name, monitor, bytes, created_at
                     FROM capture
                     WHERE deleted_at IS NULL
                     ORDER BY created_at DESC
                     LIMIT ?1",
                )
                .map_err(sql_error)?;
            let mapped = statement
                .query_map(params![i64::from(limit)], row_to_summary)
                .map_err(sql_error)?;
            for row in mapped {
                rows.push(row.map_err(sql_error)?);
            }
        }

        Ok(rows)
    }

    pub fn get(&self, id: &str) -> Result<CaptureSummary> {
        let connection = self.connection()?;
        connection
            .query_row(
                "SELECT id, kind, mode, width, height, format, file_path, thumb_path,
                        app_name, monitor, bytes, created_at
                 FROM capture
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![id],
                row_to_summary,
            )
            .optional()
            .map_err(sql_error)?
            .ok_or(ScreenxError::NotFound)
    }

    pub fn soft_delete(&self, id: &str) -> Result<()> {
        let connection = self.connection()?;
        let updated = connection
            .execute(
                "UPDATE capture SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
                params![now_millis(), id],
            )
            .map_err(sql_error)?;
        if updated == 0 {
            return Err(ScreenxError::NotFound);
        }
        Ok(())
    }

    pub fn count(&self) -> Result<u64> {
        let connection = self.connection()?;
        let count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM capture WHERE deleted_at IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(sql_error)?;
        Ok(u64::try_from(count).unwrap_or_default())
    }
}

fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<CaptureSummary> {
    let kind: String = row.get(1)?;
    let mode: String = row.get(2)?;
    let width: i64 = row.get(3)?;
    let height: i64 = row.get(4)?;
    let bytes: i64 = row.get(10)?;

    // Stored values are validated on insert; a failure here means the database
    // was written by something else, so surface it instead of guessing.
    let kind = CaptureKind::parse(&kind).map_err(|error| {
        rusqlite::Error::InvalidColumnType(1, error.to_string(), rusqlite::types::Type::Text)
    })?;
    let mode = CaptureMode::parse(&mode).map_err(|error| {
        rusqlite::Error::InvalidColumnType(2, error.to_string(), rusqlite::types::Type::Text)
    })?;

    Ok(CaptureSummary {
        id: row.get(0)?,
        kind,
        mode,
        width: u32::try_from(width).unwrap_or_default(),
        height: u32::try_from(height).unwrap_or_default(),
        format: row.get(5)?,
        file_path: row.get(6)?,
        thumb_path: row.get(7)?,
        app_name: row.get(8)?,
        monitor: row.get(9)?,
        bytes: u64::try_from(bytes).unwrap_or_default(),
        created_at: row.get(11)?,
    })
}

fn sql_error(error: rusqlite::Error) -> ScreenxError {
    ScreenxError::Storage(error.to_string())
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

/// Builds an FTS5 query. Punctuation is dropped (unbalanced quotes make MATCH
/// error) and each term is prefix-matched.
fn fts_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split_whitespace()
        .filter_map(|term| {
            let cleaned: String = term
                .chars()
                .filter(|character| character.is_alphanumeric())
                .collect();
            (!cleaned.is_empty()).then(|| format!("\"{}\"*", cleaned.to_lowercase()))
        })
        .collect();

    (!terms.is_empty()).then(|| terms.join(" "))
}

fn search_text(draft: &NewCapture, created_at: i64) -> String {
    [
        draft.app_name.as_deref().unwrap_or_default(),
        draft.mode.as_str(),
        draft.kind.as_str(),
        &utc_date(created_at),
    ]
    .join(" ")
    .to_lowercase()
}

/// `YYYY-MM-DD` in UTC.
fn utc_date(millis: i64) -> String {
    let days = millis.div_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Howard Hinnant's days-from-civil inverse.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(app: &str) -> NewCapture {
        NewCapture {
            kind: CaptureKind::Image,
            mode: CaptureMode::Region,
            width: 1200,
            height: 800,
            format: "png".into(),
            file_path: format!("/tmp/{app}.png"),
            thumb_path: None,
            app_name: Some(app.into()),
            monitor: Some("Built-in".into()),
            bytes: 42_000,
            annotation_json: None,
        }
    }

    #[test]
    fn inserts_and_lists_newest_first() {
        let store = HistoryStore::open_in_memory().expect("store");
        let first = store.insert(&draft("Figma")).expect("insert");
        let second = store.insert(&draft("Chrome")).expect("insert");
        assert_eq!(store.count().expect("count"), 2);

        let rows = store.list("", 10).expect("list");
        assert_eq!(rows.len(), 2);
        // Same millisecond inserts: order falls back to insertion order.
        assert!(rows[0].created_at >= rows[1].created_at);
        assert!(rows.iter().any(|row| row.id == first.id));
        assert!(rows.iter().any(|row| row.id == second.id));
        assert_eq!(rows[0].width, 1200);
    }

    #[test]
    fn searches_by_app_name_with_prefix() {
        let store = HistoryStore::open_in_memory().expect("store");
        store.insert(&draft("Figma")).expect("insert");
        store.insert(&draft("Chrome")).expect("insert");

        let rows = store.list("fig", 10).expect("search");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].app_name.as_deref(), Some("Figma"));

        assert!(store.list("   ", 10).expect("blank").len() == 2);
        assert!(store.list("zzz", 10).expect("no match").is_empty());
    }

    #[test]
    fn soft_delete_removes_from_list_and_get() {
        let store = HistoryStore::open_in_memory().expect("store");
        let capture = store.insert(&draft("Figma")).expect("insert");
        store.soft_delete(&capture.id).expect("delete");

        assert!(store.list("", 10).expect("list").is_empty());
        assert_eq!(store.get(&capture.id).unwrap_err().code(), "NOT_FOUND");
        assert_eq!(
            store.soft_delete(&capture.id).unwrap_err().code(),
            "NOT_FOUND"
        );
    }

    #[test]
    fn limit_is_clamped() {
        let store = HistoryStore::open_in_memory().expect("store");
        for _ in 0..3 {
            store.insert(&draft("Figma")).expect("insert");
        }
        assert_eq!(store.list("", 0).expect("list").len(), 1);
        assert_eq!(store.list("", 500).expect("list").len(), 3);
        assert_eq!(store.list("", 10).expect("list").len(), 3);
    }

    #[test]
    fn utc_dates_are_iso() {
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(86_400_000), "1970-01-02");
        assert_eq!(utc_date(1_700_000_000_000), "2023-11-14");
    }
}
