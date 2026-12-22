//! SQLite state database: dedup and failure tracking (ADR-0007, ADR-0008).
//!
//! Files are identified by the BLAKE3 hash of their content, so a renamed or
//! moved file is still recognised. Each input hash is done, failed (with an
//! attempt count) or dismissed. An append-only log records events.

use std::fs::File;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Row, params};

const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS files (
    input_hash TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    output_hash TEXT,
    status TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    error TEXT,
    updated INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS files_output_hash ON files(output_hash);
CREATE TABLE IF NOT EXISTS log (
    id INTEGER PRIMARY KEY,
    at INTEGER,
    path TEXT,
    event TEXT,
    detail TEXT
);
";

/// Identity of processed born-digital files (`crate::identity`): okra doesn't touch them,
/// so after a save with annotations only these tell it is the same document.
const IDENTITY_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS identity (
    input_hash TEXT PRIMARY KEY,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    doc_id TEXT,
    fingerprint TEXT,
    updated INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS identity_path ON identity(path);
CREATE INDEX IF NOT EXISTS identity_doc_id ON identity(doc_id);
";

/// What identifies a processed born-digital file besides its hash.
#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    pub hash: String,
    pub path: String,
    pub size: u64,
    pub doc_id: Option<String>,
    pub fingerprint: Option<String>,
}

/// BLAKE3 of the file's content, lowercase hex. Streams the file.
pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut hasher = blake3::Hasher::new();
    let mut file = File::open(path)?;
    io::copy(&mut file, &mut hasher)?;
    Ok(hasher.finalize().to_hex().to_string())
}

/// Processing status of an input hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Done,
    Failed,
    Dismissed,
    /// Held in the queue by the user (`h`): queued again held after a restart.
    Held,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Done => "done",
            Status::Failed => "failed",
            Status::Dismissed => "dismissed",
            Status::Held => "held",
        }
    }

    fn parse(s: &str) -> Option<Status> {
        match s {
            "done" => Some(Status::Done),
            "failed" => Some(Status::Failed),
            "dismissed" => Some(Status::Dismissed),
            "held" => Some(Status::Held),
            _ => None,
        }
    }
}

/// One row of the `files` table.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// Last path the file was seen at.
    pub path: String,
    pub input_hash: String,
    pub output_hash: Option<String>,
    pub status: Status,
    /// Failed attempts for this input hash.
    pub attempts: u32,
    /// Last error message.
    pub error: Option<String>,
    /// Unix seconds.
    pub updated: i64,
}

/// One row of the event log.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    pub at: i64,
    pub path: Option<String>,
    pub event: String,
    pub detail: String,
    /// How many times this file was skipped, this entry standing for them all (`log`).
    pub repeats: i64,
}

/// The state database, and the plain-text log file next to it (`okra.log`).
pub struct State {
    conn: Connection,
    log_file: Option<std::path::PathBuf>,
}

/// The log file is renamed to `okra.log.1` (replacing an older one) beyond this size.
const LOG_FILE_MAX: u64 = 5 * 1024 * 1024;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn record_from_row(row: &Row) -> rusqlite::Result<Record> {
    let status: String = row.get(3)?;
    let status = Status::parse(&status).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            format!("unknown status {status:?}").into(),
        )
    })?;
    Ok(Record {
        path: row.get(0)?,
        input_hash: row.get(1)?,
        output_hash: row.get(2)?,
        status,
        attempts: row.get(4)?,
        error: row.get(5)?,
        updated: row.get(6)?,
    })
}

impl State {
    /// Opens the database, creating parent directories, the file and the
    /// schema if needed. Uses WAL journal mode.
    pub fn open(path: &Path) -> anyhow::Result<State> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let mut state = Self::init(conn)?;
        state.log_file = Some(path.with_file_name("okra.log"));
        Ok(state)
    }

    /// An in-memory database (for tests).
    pub fn open_in_memory() -> rusqlite::Result<State> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<State> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            conn.execute_batch(SCHEMA)?;
            conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        // Born-digital files' identity (`identity`): added later, so created in older
        // databases too.
        conn.execute_batch(IDENTITY_SCHEMA)?;
        // A skip's repeat count (`log`): added later, so added to older databases too.
        let repeats: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('log') WHERE name = 'repeats'",
            [],
            |r| r.get(0),
        )?;
        if repeats == 0 {
            conn.execute(
                "ALTER TABLE log ADD COLUMN repeats INTEGER NOT NULL DEFAULT 1",
                [],
            )?;
        }
        Ok(State {
            conn,
            log_file: None,
        })
    }

    /// Remembers what identifies a processed born-digital file beyond its hash: its size,
    /// its XMP document ID and its page-text fingerprint (`identity`), for recognising it
    /// after a save with annotations.
    pub fn record_identity(
        &self,
        path: &str,
        hash: &str,
        size: u64,
        doc_id: Option<&str>,
        fingerprint: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO identity (input_hash, path, size, doc_id, fingerprint, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(input_hash) DO UPDATE SET path = ?2, size = ?3, doc_id = ?4,
                 fingerprint = ?5, updated = ?6",
            params![hash, path, size as i64, doc_id, fingerprint, now()],
        )?;
        Ok(())
    }

    /// The identities recorded at `path` or with document ID `doc_id`, newest first.
    pub fn identities(&self, path: &str, doc_id: Option<&str>) -> rusqlite::Result<Vec<Identity>> {
        let mut stmt = self.conn.prepare(
            "SELECT input_hash, path, size, doc_id, fingerprint FROM identity
             WHERE path = ?1 OR (?2 IS NOT NULL AND doc_id = ?2)
             ORDER BY updated DESC LIMIT 20",
        )?;
        let rows = stmt.query_map(params![path, doc_id], |r| {
            Ok(Identity {
                hash: r.get(0)?,
                path: r.get(1)?,
                size: r.get::<_, i64>(2)? as u64,
                doc_id: r.get(3)?,
                fingerprint: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    /// The record whose input_hash or output_hash equals `hash`
    /// (most recently updated first).
    pub fn find_by_hash(&self, hash: &str) -> rusqlite::Result<Option<Record>> {
        self.conn
            .query_row(
                "SELECT path, input_hash, output_hash, status, attempts, error, updated
                 FROM files WHERE input_hash = ?1 OR output_hash = ?1
                 ORDER BY updated DESC LIMIT 1",
                params![hash],
                record_from_row,
            )
            .optional()
    }

    /// Marks `input_hash` done, with the output's hash if a new file was
    /// written. Resets attempts and error.
    pub fn record_done(
        &self,
        path: &str,
        input_hash: &str,
        output_hash: Option<&str>,
    ) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO files (input_hash, path, output_hash, status, attempts, error, updated)
             VALUES (?1, ?2, ?3, ?4, 0, NULL, ?5)
             ON CONFLICT(input_hash) DO UPDATE SET path = ?2, output_hash = ?3,
                 status = ?4, attempts = 0, error = NULL, updated = ?5",
            params![input_hash, path, output_hash, Status::Done.as_str(), now()],
        )?;
        Ok(())
    }

    /// Records a failed attempt for `input_hash`; returns the attempts so far
    /// (1 on the first failure). Keeps output_hash as is.
    pub fn record_failure(
        &self,
        path: &str,
        input_hash: &str,
        error: &str,
    ) -> rusqlite::Result<u32> {
        self.conn.query_row(
            "INSERT INTO files (input_hash, path, status, attempts, error, updated)
             VALUES (?1, ?2, ?3, 1, ?4, ?5)
             ON CONFLICT(input_hash) DO UPDATE SET path = ?2, status = ?3,
                 attempts = attempts + 1, error = ?4, updated = ?5
             RETURNING attempts",
            params![input_hash, path, Status::Failed.as_str(), error, now()],
            |r| r.get(0),
        )
    }

    /// Marks `input_hash` dismissed. Keeps attempts, error and output_hash.
    pub fn dismiss(&self, path: &str, input_hash: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO files (input_hash, path, status, updated) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(input_hash) DO UPDATE SET path = ?2, status = ?3, updated = ?4",
            params![input_hash, path, Status::Dismissed.as_str(), now()],
        )?;
        Ok(())
    }

    /// Marks `input_hash` held (`Status::Held`).
    pub fn hold(&self, path: &str, input_hash: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT INTO files (input_hash, path, status, updated) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(input_hash) DO UPDATE SET path = ?2, status = ?3, updated = ?4",
            params![input_hash, path, Status::Held.as_str(), now()],
        )?;
        Ok(())
    }

    /// Takes back `hold`: the file is processed again.
    pub fn release(&self, input_hash: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM files WHERE input_hash = ?1 AND status = ?2",
            params![input_hash, Status::Held.as_str()],
        )?;
        Ok(())
    }

    /// Appends an event to the log (shown in the terminal UI) and a line to the log file.
    ///
    /// A file skipped again (an annotated document saved again and again) keeps one `skip`
    /// entry, the newest, counting the earlier ones (owner, PLAN 22: the log shows one line
    /// per file, brought to the top when repeated); the log file keeps every one.
    pub fn log(&self, path: Option<&str>, event: &str, detail: &str) -> rusqlite::Result<()> {
        let mut repeats = 1i64;
        if event == "skip"
            && let Some(p) = path
        {
            let before: i64 = self.conn.query_row(
                "SELECT COALESCE(SUM(repeats), 0) FROM log WHERE event = 'skip' AND path = ?1",
                params![p],
                |r| r.get(0),
            )?;
            if before > 0 {
                self.conn.execute(
                    "DELETE FROM log WHERE event = 'skip' AND path = ?1",
                    params![p],
                )?;
                repeats += before;
            }
        }
        self.conn.execute(
            "INSERT INTO log (at, path, event, detail, repeats) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![now(), path, event, detail, repeats],
        )?;
        // Finished and failed files get a block of their own (`note`).
        if !matches!(event, "done" | "failed") {
            let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S %z");
            let mut line = format!("{stamp}  {event}");
            for part in [path.unwrap_or(""), detail] {
                if !part.is_empty() {
                    line += "  ";
                    line += part;
                }
            }
            self.note(&(line + "\n"));
        }
        Ok(())
    }

    /// Appends `text` to the log file (`okra.log` next to the database), rotating it to
    /// `okra.log.1` beyond `LOG_FILE_MAX`. Best effort: the log file never stops the work.
    pub fn note(&self, text: &str) {
        use std::io::Write;
        let Some(path) = &self.log_file else { return };
        if std::fs::metadata(path).is_ok_and(|m| m.len() > LOG_FILE_MAX) {
            let _ = std::fs::rename(path, path.with_extension("log.1"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = f.write_all(text.as_bytes());
        }
    }

    /// The log file's path, if the database is on disk.
    pub fn log_file(&self) -> Option<&Path> {
        self.log_file.as_deref()
    }

    /// Forgets every file (done, failed, dismissed): they are checked again when next seen.
    /// Returns how many records were deleted.
    pub fn forget_all(&self) -> rusqlite::Result<usize> {
        self.conn.execute("DELETE FROM identity", [])?;
        self.conn.execute("DELETE FROM files", [])
    }

    /// Forgets the file with content `hash`, as input or as okra's output; for a born-digital
    /// file also its identity, with its other saved versions (same path or document ID), or
    /// an earlier version would still recognise it as saved again (`job::resaved`).
    pub fn forget(&self, hash: &str) -> rusqlite::Result<usize> {
        self.conn.execute(
            "DELETE FROM identity WHERE input_hash = ?1
                 OR path IN (SELECT path FROM identity WHERE input_hash = ?1)
                 OR doc_id IN (SELECT doc_id FROM identity WHERE input_hash = ?1
                               AND doc_id IS NOT NULL)",
            params![hash],
        )?;
        self.conn.execute(
            "DELETE FROM files WHERE input_hash = ?1 OR output_hash = ?1",
            params![hash],
        )
    }

    /// Forgets the identities recorded at any of `paths` or with document ID `doc_id` (PLAN
    /// 31): a file annotated after okra processed it, forgotten before okra saw the annotated
    /// version, has no record under its new hash, but `job::resaved` would still know it by
    /// its path or ID and skip it. The number of identities forgotten.
    pub fn forget_identities(
        &self,
        paths: &[String],
        doc_id: Option<&str>,
    ) -> rusqlite::Result<usize> {
        let mut n = 0;
        for path in paths {
            n += self
                .conn
                .execute("DELETE FROM identity WHERE path = ?1", params![path])?;
        }
        if let Some(id) = doc_id {
            n += self
                .conn
                .execute("DELETE FROM identity WHERE doc_id = ?1", params![id])?;
        }
        Ok(n)
    }

    /// Deletes all log entries.
    pub fn clear_log(&self) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM log", []).map(|_| ())
    }

    /// The newest log entry's id, 0 for none: where a running okra starts to look for
    /// `forget` entries (`forgotten_since`).
    pub fn last_log_id(&self) -> rusqlite::Result<i64> {
        self.conn
            .query_row("SELECT COALESCE(MAX(id), 0) FROM log", [], |r| r.get(0))
    }

    /// The `forget` entries after log entry `after`, oldest first: (id, the file's path, or
    /// None for all files). `okra forget` in another terminal writes them, and a running
    /// okra hands those files out again (owner: a forgotten file waited until moved).
    pub fn forgotten_since(&self, after: i64) -> rusqlite::Result<Vec<(i64, Option<String>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path FROM log WHERE event = 'forget' AND id > ?1 ORDER BY id")?;
        let rows = stmt.query_map(params![after], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// The newest `limit` log entries, newest first.
    pub fn recent_log(&self, limit: usize) -> rusqlite::Result<Vec<LogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT at, path, event, detail, repeats FROM log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(LogEntry {
                at: r.get(0)?,
                path: r.get(1)?,
                event: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                detail: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                repeats: r.get(4)?,
            })
        })?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("okra-state-{name}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn identities_by_path_or_document_id_and_forgotten_with_their_versions() {
        let s = State::open_in_memory().unwrap();
        s.record_identity("/a/X.pdf", "h1", 100, Some("uuid:1"), Some("f1"))
            .unwrap();
        s.record_identity("/a/X.pdf", "h2", 120, Some("uuid:1"), Some("f1"))
            .unwrap();
        s.record_identity("/b/Y.pdf", "h3", 50, Some("uuid:2"), None)
            .unwrap();
        assert_eq!(s.identities("/a/X.pdf", None).unwrap().len(), 2);
        // The same document under another name, found by its document ID.
        assert_eq!(
            s.identities("/c/copy.pdf", Some("uuid:1")).unwrap().len(),
            2
        );
        assert!(s.identities("/c/other.pdf", None).unwrap().is_empty());
        // Forgetting the latest version forgets the earlier one too (same path and ID).
        s.forget("h2").unwrap();
        assert!(s.identities("/a/X.pdf", Some("uuid:1")).unwrap().is_empty());
        assert_eq!(s.identities("/b/Y.pdf", None).unwrap().len(), 1);
        s.forget_all().unwrap();
        assert!(s.identities("/b/Y.pdf", None).unwrap().is_empty());
    }

    #[test]
    fn an_annotated_version_okra_never_saw_is_forgotten_by_path_or_document_id() {
        // PLAN 31: processed as h1; annotated since (a new hash okra has no record of).
        let s = State::open_in_memory().unwrap();
        s.record_identity("/a/X.pdf", "h1", 100, Some("uuid:1"), Some("f1"))
            .unwrap();
        s.record_identity("/b/Y.pdf", "h2", 50, Some("uuid:2"), None)
            .unwrap();
        assert_eq!(s.forget("h9").unwrap(), 0);
        assert_eq!(
            s.forget_identities(&["X.pdf".into(), "/a/X.pdf".into()], None)
                .unwrap(),
            1
        );
        assert!(s.identities("/a/X.pdf", Some("uuid:1")).unwrap().is_empty());
        // Moved since: found by its document ID.
        assert_eq!(
            s.forget_identities(&["/c/Y.pdf".into()], Some("uuid:2"))
                .unwrap(),
            1
        );
        assert!(s.identities("/b/Y.pdf", None).unwrap().is_empty());
    }

    #[test]
    fn hash_file_matches_blake3() {
        let path = temp_path("hash");
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let got = hash_file(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(got, blake3::hash(&bytes).to_hex().to_string());
    }

    #[test]
    fn find_by_input_and_output_hash() {
        let s = State::open_in_memory().unwrap();
        s.record_done("/a/x.pdf", "in1", Some("out1")).unwrap();
        let by_in = s.find_by_hash("in1").unwrap().unwrap();
        assert_eq!(by_in.status, Status::Done);
        assert_eq!(by_in.output_hash.as_deref(), Some("out1"));
        let by_out = s.find_by_hash("out1").unwrap().unwrap();
        assert_eq!(by_out.input_hash, "in1");
        assert_eq!(s.find_by_hash("nope").unwrap(), None);
    }

    #[test]
    fn forget_entries_are_read_after_a_point() {
        let s = State::open_in_memory().unwrap();
        s.log(None, "start", "").unwrap();
        let start = s.last_log_id().unwrap();
        assert!(s.forgotten_since(start).unwrap().is_empty());
        s.log(Some("/a/X.pdf"), "forget", "record forgotten")
            .unwrap();
        s.log(None, "done", "").unwrap();
        s.log(None, "forget", "2 file record(s) forgotten").unwrap();
        let got = s.forgotten_since(start).unwrap();
        let paths: Vec<_> = got.iter().map(|(_, p)| p.as_deref()).collect();
        assert_eq!(paths, [Some("/a/X.pdf"), None]);
        assert!(s.forgotten_since(got[1].0).unwrap().is_empty());
    }

    #[test]
    fn forget_one_by_either_hash_or_all() {
        let s = State::open_in_memory().unwrap();
        s.record_done("/a/x.pdf", "in1", Some("out1")).unwrap();
        s.record_failure("/a/y.pdf", "in2", "boom").unwrap();
        s.dismiss("/a/z.pdf", "in3").unwrap();
        assert_eq!(s.forget("out1").unwrap(), 1);
        assert_eq!(s.find_by_hash("in1").unwrap(), None);
        assert_eq!(s.forget("nope").unwrap(), 0);
        assert_eq!(s.forget_all().unwrap(), 2);
        assert_eq!(s.find_by_hash("in2").unwrap(), None);
        assert_eq!(s.find_by_hash("in3").unwrap(), None);
    }

    #[test]
    fn failures_count_and_done_resets() {
        let s = State::open_in_memory().unwrap();
        assert_eq!(s.record_failure("/a/x.pdf", "h", "boom").unwrap(), 1);
        assert_eq!(s.record_failure("/b/x.pdf", "h", "boom2").unwrap(), 2);
        let r = s.find_by_hash("h").unwrap().unwrap();
        assert_eq!(r.status, Status::Failed);
        assert_eq!(r.path, "/b/x.pdf");
        assert_eq!(r.error.as_deref(), Some("boom2"));
        s.record_done("/b/x.pdf", "h", None).unwrap();
        let r = s.find_by_hash("h").unwrap().unwrap();
        assert_eq!(r.status, Status::Done);
        assert_eq!(r.attempts, 0);
        assert_eq!(r.error, None);
    }

    #[test]
    fn dismiss_sets_status() {
        let s = State::open_in_memory().unwrap();
        s.dismiss("/a/x.pdf", "h").unwrap();
        assert_eq!(
            s.find_by_hash("h").unwrap().unwrap().status,
            Status::Dismissed
        );
        s.record_failure("/a/y.pdf", "g", "err").unwrap();
        s.dismiss("/a/y.pdf", "g").unwrap();
        let r = s.find_by_hash("g").unwrap().unwrap();
        assert_eq!(r.status, Status::Dismissed);
        assert_eq!(r.attempts, 1);
    }

    #[test]
    fn log_newest_first_and_limited() {
        let s = State::open_in_memory().unwrap();
        for i in 0..5 {
            s.log(Some("/a/x.pdf"), "ev", &format!("d{i}")).unwrap();
        }
        s.log(None, "start", "").unwrap();
        let entries = s.recent_log(3).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].event, "start");
        assert_eq!(entries[0].path, None);
        assert_eq!(entries[1].detail, "d4");
        assert_eq!(entries[2].detail, "d3");
    }

    #[test]
    fn a_file_skipped_again_keeps_one_entry_brought_to_the_top() {
        let s = State::open_in_memory().unwrap();
        s.log(Some("/a/x.pdf"), "skip", "saved again").unwrap();
        s.log(Some("/a/y.pdf"), "done", "ok").unwrap();
        s.log(Some("/a/x.pdf"), "skip", "saved again").unwrap();
        s.log(Some("/a/z.pdf"), "skip", "okra output (marker)")
            .unwrap();
        s.log(Some("/a/x.pdf"), "skip", "saved again").unwrap();
        let e = s.recent_log(10).unwrap();
        let shown: Vec<_> = e
            .iter()
            .map(|e| (e.path.as_deref().unwrap(), e.event.as_str(), e.repeats))
            .collect();
        assert_eq!(
            shown,
            [
                ("/a/x.pdf", "skip", 3),
                ("/a/z.pdf", "skip", 1),
                ("/a/y.pdf", "done", 1)
            ]
        );
    }

    #[test]
    fn an_older_log_table_gets_the_repeat_count() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)
            .unwrap();
        conn.execute(
            "INSERT INTO log (at, path, event, detail) VALUES (1, '/a/x.pdf', 'skip', 'old')",
            [],
        )
        .unwrap();
        let s = State::init(conn).unwrap();
        s.log(Some("/a/x.pdf"), "skip", "new").unwrap();
        let e = s.recent_log(10).unwrap();
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].detail.as_str(), e[0].repeats), ("new", 2));
    }

    #[test]
    fn file_db_persists_across_reopen() {
        let dir = temp_path("db");
        let db = dir.join("sub").join("state.sqlite");
        {
            let s = State::open(&db).unwrap();
            s.record_done("/a/x.pdf", "in1", Some("out1")).unwrap();
            s.log(None, "ev", "kept").unwrap();
        }
        let s = State::open(&db).unwrap();
        let r = s.find_by_hash("out1").unwrap().unwrap();
        assert_eq!(r.input_hash, "in1");
        assert_eq!(s.recent_log(10).unwrap()[0].detail, "kept");
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
