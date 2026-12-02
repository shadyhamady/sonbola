//! Whole-database export / import and reset.
//!
//! A backup is a plain SQLite file (`VACUUM INTO` snapshot), so it is one file the user can copy
//! anywhere. Import validates the file, then replaces the live database through SQLite's online
//! backup API, so the open connection stays valid.

use std::path::Path;
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags, params_from_iter};

use crate::db;
use crate::error::{AppError, AppResult, invalid};

/// Settings that survive `reset_data` (the bakery's identity, not its records).
const KEPT_SETTINGS: &[&str] = &[
    "bakery_name",
    "currency_symbol",
    "currency_decimals",
    "tank_capacity_l",
    "pin_salt",
    "pin_hash",
    "recovery_salt",
    "recovery_hash",
];

const NOT_A_BACKUP: &str = "الملف ليس نسخة احتياطية صالحة لسنبلة";

fn copy_into(src: &Connection, dst: &mut Connection) -> AppResult<()> {
    Backup::new(src, dst)?.run_to_completion(256, Duration::ZERO, None)?;
    Ok(())
}

/// Writes a consistent snapshot of the database to `path`, replacing any existing file.
pub fn export_to(conn: &Connection, path: &Path) -> AppResult<()> {
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    conn.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
    // Leave the file in rollback-journal mode so it is a single self-contained file.
    let out = Connection::open(path)?;
    out.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
    Ok(())
}

/// Opens `path` read-only and checks that it is a Sonbola database this build can read.
fn open_backup(path: &Path) -> AppResult<Connection> {
    let not_backup = |_| AppError::Validation(NOT_A_BACKUP.to_string());
    let src = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(not_backup)?;
    let version: i64 = src.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(not_backup)?;
    let tables: i64 = src
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('settings', 'ingredients', 'products', 'sales')",
            [],
            |r| r.get(0),
        )
        .map_err(not_backup)?;
    if tables != 4 || version < 1 {
        return invalid(NOT_A_BACKUP);
    }
    if version > db::SCHEMA_VERSION {
        return invalid("هذه النسخة أحدث من إصدار التطبيق، حدّث سنبلة أولاً");
    }
    let check: String = src.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(not_backup)?;
    if check != "ok" {
        return invalid("ملف النسخة الاحتياطية تالف");
    }
    Ok(src)
}

/// Replaces all data with the backup at `path`. When `safety_copy` is given, the current data is
/// exported there first so a mistaken import can be undone.
pub fn import_from(conn: &mut Connection, path: &Path, safety_copy: Option<&Path>) -> AppResult<()> {
    let src = open_backup(path)?;
    if let Some(p) = safety_copy {
        export_to(conn, p)?;
    }
    let machine = take_machine(conn)?;
    copy_into(&src, conn)?;
    drop(src);
    // The file may come from an older schema; also restores WAL mode and foreign keys.
    db::configure(conn)?;
    restore_machine(conn, machine)
}

const DEVICE_COLUMNS: &str = "id, name, role, token_hash, app_version, paired_at, last_seen_at, revoked_at";

/// This PC's identity and paired devices. They belong to the machine, not to the data, so import and
/// reset carry them over instead of taking them from the backup or the empty starter database.
struct Machine {
    server_id: String,
    devices: Vec<Vec<Value>>,
}

fn take_machine(conn: &Connection) -> AppResult<Machine> {
    let server_id = conn.query_row("SELECT value FROM settings WHERE key = 'server_id'", [], |r| r.get(0))?;
    let mut stmt = conn.prepare(&format!("SELECT {DEVICE_COLUMNS} FROM devices"))?;
    let devices = stmt
        .query_map([], |r| (0..8).map(|i| r.get::<_, Value>(i)).collect::<Result<Vec<_>, _>>())?
        .collect::<Result<_, _>>()?;
    Ok(Machine { server_id, devices })
}

/// Puts the machine identity back and gives the data a new epoch, so paired devices drop their cache.
fn restore_machine(conn: &mut Connection, machine: Machine) -> AppResult<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM devices", [])?;
    for row in machine.devices {
        tx.execute(&format!("INSERT INTO devices ({DEVICE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"), params_from_iter(row))?;
    }
    tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('server_id', ?1)", [machine.server_id])?;
    tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('db_epoch', lower(hex(randomblob(16))))", [])?;
    tx.commit()?;
    Ok(())
}

/// Deletes every record and restores the empty starter lists, keeping the bakery name, currency,
/// tank capacity, PIN and the machine identity (server id, paired devices).
pub fn reset_data(conn: &mut Connection) -> AppResult<()> {
    let kept: Vec<(String, String)> = {
        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|(k, _)| KEPT_SETTINGS.contains(&k.as_str()))
            .collect()
    };
    let machine = take_machine(conn)?;
    let fresh = db::open_in_memory()?;
    copy_into(&fresh, conn)?;
    db::configure(conn)?;
    restore_machine(conn, machine)?;
    for (k, v) in kept {
        conn.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", [k, v])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::*;
    use crate::services::testutil::*;
    use crate::services::{settings, suppliers};

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sonbola-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn supplier(c: &Connection, name: &str) {
        suppliers::create_supplier(
            c,
            SupplierInput { id: None, name: name.into(), contact_person: None, phone: None, supplies: None },
        )
        .unwrap();
    }

    fn supplier_count(c: &Connection) -> i64 {
        c.query_row("SELECT COUNT(*) FROM suppliers", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn export_then_import_restores_state_and_keeps_safety_copy() {
        let dir = tmp("roundtrip");
        let mut live = db::open(&dir.join("live.db")).unwrap();
        let input = base_settings(&live);
        settings::save_settings(&mut live, input).unwrap();
        supplier(&live, "مطاحن");

        let backup = dir.join("backup.sonbola");
        export_to(&live, &backup).unwrap();
        assert!(!dir.join("backup.sonbola-wal").exists());

        supplier(&live, "مورد لاحق");
        assert_eq!(supplier_count(&live), 2);

        let safety = dir.join("before.sonbola");
        import_from(&mut live, &backup, Some(&safety)).unwrap();
        assert_eq!(supplier_count(&live), 1);
        assert_eq!(settings::get_settings(&live).unwrap().bakery_name, "سنبلة");
        // The safety copy still holds the 2 suppliers that the import replaced.
        let before = Connection::open(&safety).unwrap();
        assert_eq!(supplier_count(&before), 2);
        // Connection still writable afterwards.
        supplier(&live, "مورد جديد");
        assert_eq!(supplier_count(&live), 2);
    }

    #[test]
    fn import_rejects_foreign_or_corrupt_files() {
        let dir = tmp("reject");
        let mut live = db::open(&dir.join("live.db")).unwrap();
        supplier(&live, "مطاحن");

        let garbage = dir.join("garbage.sonbola");
        std::fs::write(&garbage, b"definitely not sqlite, just some text padding".repeat(50)).unwrap();
        assert_eq!(err(import_from(&mut live, &garbage, None)), NOT_A_BACKUP);

        let other = dir.join("other.db");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE t(x); PRAGMA user_version = 1;").unwrap();
        assert_eq!(err(import_from(&mut live, &other, None)), NOT_A_BACKUP);

        let newer = dir.join("newer.sonbola");
        export_to(&live, &newer).unwrap();
        Connection::open(&newer).unwrap().execute_batch("PRAGMA user_version = 99;").unwrap();
        assert!(err(import_from(&mut live, &newer, None)).contains("أحدث"));

        // Nothing was replaced by the failed imports.
        assert_eq!(supplier_count(&live), 1);
    }

    #[test]
    fn reset_clears_records_but_keeps_identity() {
        let dir = tmp("reset");
        let mut live = db::open(&dir.join("live.db")).unwrap();
        let mut input = base_settings(&live);
        input.bakery_name = "مخبز الأمل".into();
        input.currency_symbol = "د.ك".into();
        input.currency_decimals = 3;
        settings::save_settings(&mut live, input).unwrap();
        supplier(&live, "مطاحن");

        reset_data(&mut live).unwrap();

        assert_eq!(supplier_count(&live), 0);
        let s = settings::get_settings(&live).unwrap();
        assert_eq!((s.bakery_name.as_str(), s.currency_symbol.as_str(), s.currency_decimals), ("مخبز الأمل", "د.ك", 3));
        assert!(s.is_configured);
        // Starter lists are back, and the diesel / default-baker settings point at them.
        assert_eq!(s.diesel_ingredient_id, Some(id_of(&live, "ingredients", "ديزل")));
        assert_eq!(s.default_baker_id, Some(id_of(&live, "staff", "رئيس الخبازين")));
    }

    fn setting(c: &Connection, key: &str) -> String {
        c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).unwrap()
    }

    fn pair(c: &Connection, name: &str) {
        c.execute(
            "INSERT INTO devices (name, role, token_hash, paired_at, last_seen_at) VALUES (?1, 'pos', ?1, 1, 2)",
            [name],
        )
        .unwrap();
    }

    fn device_names(c: &Connection) -> Vec<String> {
        let mut stmt = c.prepare("SELECT name FROM devices ORDER BY id").unwrap();
        stmt.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn reset_keeps_machine_identity_and_rotates_epoch() {
        let dir = tmp("reset-machine");
        let mut live = db::open(&dir.join("live.db")).unwrap();
        pair(&live, "tablet");
        let (server, epoch) = (setting(&live, "server_id"), setting(&live, "db_epoch"));
        assert_eq!(server.len(), 32);

        reset_data(&mut live).unwrap();

        assert_eq!(setting(&live, "server_id"), server);
        assert_ne!(setting(&live, "db_epoch"), epoch);
        assert_eq!(device_names(&live), ["tablet"]);
        let seen: i64 = live.query_row("SELECT last_seen_at FROM devices", [], |r| r.get(0)).unwrap();
        assert_eq!(seen, 2);
    }

    #[test]
    fn import_keeps_this_pcs_devices_not_the_backups() {
        let dir = tmp("import-machine");
        let other = db::open(&dir.join("other.db")).unwrap();
        pair(&other, "other phone");
        supplier(&other, "مطاحن");
        let backup = dir.join("other.sonbola");
        export_to(&other, &backup).unwrap();

        let mut live = db::open(&dir.join("live.db")).unwrap();
        pair(&live, "tablet");
        let (server, epoch) = (setting(&live, "server_id"), setting(&live, "db_epoch"));

        import_from(&mut live, &backup, None).unwrap();

        assert_eq!(supplier_count(&live), 1);
        assert_eq!(setting(&live, "server_id"), server);
        assert_ne!(setting(&live, "db_epoch"), epoch);
        assert_ne!(setting(&live, "db_epoch"), setting(&other, "db_epoch"));
        assert_eq!(device_names(&live), ["tablet"]);
    }

    #[test]
    fn importing_a_pre_sync_backup_migrates_it() {
        let dir = tmp("import-v2");
        let old = dir.join("old.sonbola");
        {
            let c = db::open(&old).unwrap();
            c.execute_batch(
                "DROP TABLE devices; DROP TABLE sync_ops;
                 DROP INDEX idx_shifts_uuid; DROP INDEX idx_sales_uuid;
                 ALTER TABLE shifts DROP COLUMN uuid; ALTER TABLE shifts DROP COLUMN device_id;
                 ALTER TABLE sales DROP COLUMN uuid; ALTER TABLE sales DROP COLUMN device_id;
                 DELETE FROM settings WHERE key IN ('server_id', 'db_epoch');
                 PRAGMA user_version = 2; PRAGMA journal_mode = DELETE;",
            )
            .unwrap();
        }
        let mut live = db::open(&dir.join("live.db")).unwrap();
        pair(&live, "tablet");
        let server = setting(&live, "server_id");

        import_from(&mut live, &old, None).unwrap();

        assert_eq!(setting(&live, "server_id"), server);
        assert_eq!(device_names(&live), ["tablet"]);
        live.execute("INSERT INTO sync_ops (uuid, device_id, kind, status, received_at) VALUES ('u', 1, 'sale', 'applied', 1)", [])
            .unwrap();
    }
}
