//! The device's own SQLite file: pairing, a cache of the last snapshot, and the outbox of operations not yet
//! accepted by the PC. The outbox is the only place unsent sales and entries live, so it is written before the
//! UI reports success and survives app restarts.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::Result;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pairing (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  server_id TEXT NOT NULL,
  token TEXT NOT NULL,
  host TEXT NOT NULL,
  port INTEGER NOT NULL,
  device_id INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS cache (key TEXT PRIMARY KEY, json TEXT NOT NULL, fetched_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS outbox (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  uuid TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL,
  payload_json TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'sent', 'rejected')),
  error TEXT
);
";

#[derive(Debug, Clone, PartialEq)]
pub struct Pairing {
    pub server_id: String,
    pub token: String,
    pub host: String,
    pub port: u16,
    pub device_id: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutboxItem {
    pub seq: i64,
    pub uuid: String,
    pub kind: String,
    pub data: serde_json::Value,
    pub created_at: i64,
    /// `pending` or `rejected`.
    pub status: String,
    pub error: Option<String>,
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store(conn))
    }

    pub fn pairing(&self) -> Result<Option<Pairing>> {
        Ok(self
            .0
            .query_row("SELECT server_id, token, host, port, device_id FROM pairing", [], |r| {
                Ok(Pairing {
                    server_id: r.get(0)?,
                    token: r.get(1)?,
                    host: r.get(2)?,
                    port: r.get(3)?,
                    device_id: r.get(4)?,
                })
            })
            .optional()?)
    }

    pub fn set_pairing(&self, p: &Pairing) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO pairing (id, server_id, token, host, port, device_id) VALUES (1, ?1, ?2, ?3, ?4, ?5)",
            params![p.server_id, p.token, p.host, p.port, p.device_id],
        )?;
        Ok(())
    }

    pub fn set_host(&self, host: &str) -> Result<()> {
        self.0.execute("UPDATE pairing SET host = ?1", [host])?;
        Ok(())
    }

    /// Forgets the PC and its data; the outbox is kept unless `drop_outbox`.
    pub fn clear_pairing(&self, drop_outbox: bool) -> Result<()> {
        self.0.execute_batch(
            "DELETE FROM pairing; DELETE FROM cache; DELETE FROM meta; DELETE FROM outbox WHERE status = 'sent';",
        )?;
        if drop_outbox {
            self.0.execute("DELETE FROM outbox", [])?;
        }
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])?;
        Ok(())
    }

    pub fn cache(&self, key: &str) -> Result<Option<(serde_json::Value, i64)>> {
        let row: Option<(String, i64)> = self
            .0
            .query_row("SELECT json, fetched_at FROM cache WHERE key = ?1", [key], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        row.map(|(json, at)| Ok((serde_json::from_str(&json)?, at))).transpose()
    }

    /// Forgets the snapshot, and the sent operations that only mattered on top of it.
    pub fn clear_cache(&self) -> Result<()> {
        self.0.execute_batch("DELETE FROM cache; DELETE FROM outbox WHERE status = 'sent';")?;
        Ok(())
    }

    pub fn push(&self, uuid: &str, kind: &str, data: &serde_json::Value) -> Result<i64> {
        self.0.execute(
            "INSERT INTO outbox (uuid, kind, payload_json, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![uuid, kind, data.to_string(), now_ms()],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    fn items(&self, filter: &str) -> Result<Vec<OutboxItem>> {
        let mut stmt = self.0.prepare(&format!(
            "SELECT seq, uuid, kind, payload_json, created_at, status, error FROM outbox {filter} ORDER BY seq"
        ))?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, String>(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })?;
        rows.map(|row| {
            let (seq, uuid, kind, json, created_at, status, error) = row?;
            Ok(OutboxItem { seq, uuid, kind, data: serde_json::from_str(&json)?, created_at, status, error })
        })
        .collect()
    }

    pub fn pending(&self) -> Result<Vec<OutboxItem>> {
        self.items("WHERE status = 'pending'")
    }

    /// Pending and rejected operations, oldest first (what the user may need to see or act on).
    pub fn outbox(&self) -> Result<Vec<OutboxItem>> {
        self.items("WHERE status <> 'sent'")
    }

    /// Operations not yet reflected in the cached snapshot (pending, or applied on the PC but sent after the last
    /// pull), oldest first: what a device must replay on top of the snapshot for its local view.
    pub fn unreflected(&self) -> Result<Vec<OutboxItem>> {
        self.items("WHERE status IN ('pending', 'sent')")
    }

    pub fn pending_count(&self) -> Result<i64> {
        Ok(self.0.query_row("SELECT COUNT(*) FROM outbox WHERE status = 'pending'", [], |r| r.get(0))?)
    }

    /// Applied on the PC; kept until a snapshot that includes it is stored (`set_snapshot`).
    pub fn mark_sent(&self, uuid: &str) -> Result<()> {
        self.0.execute("UPDATE outbox SET status = 'sent', error = NULL WHERE uuid = ?1", [uuid])?;
        Ok(())
    }

    /// Stores a fresh snapshot and drops the sent operations it now includes, atomically for local views.
    pub fn set_snapshot(&mut self, value: &serde_json::Value) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO cache (key, json, fetched_at) VALUES ('snapshot', ?1, ?2)",
            params![value.to_string(), now_ms()],
        )?;
        tx.execute("DELETE FROM outbox WHERE status = 'sent'", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn mark_rejected(&self, uuid: &str, error: &str) -> Result<()> {
        self.0.execute("UPDATE outbox SET status = 'rejected', error = ?2 WHERE uuid = ?1", [uuid, error])?;
        Ok(())
    }

    /// Removes one operation (a rejected one the user discards, or any one the user cancels).
    pub fn discard(&self, seq: i64) -> Result<bool> {
        Ok(self.0.execute("DELETE FROM outbox WHERE seq = ?1", [seq])? == 1)
    }

    pub fn discard_pending(&self) -> Result<()> {
        self.0.execute("DELETE FROM outbox WHERE status = 'pending'", [])?;
        Ok(())
    }
}
