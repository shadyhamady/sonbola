//! Pairing Android devices with this PC and authenticating their requests.
//!
//! Pairing: the PC shows a one-time 6-digit code (also inside a QR code) valid for 10 minutes; a device that
//! sends it receives a random token. Only the token's SHA-256 is stored. Five wrong codes cancel the pairing so
//! it cannot be guessed. Tokens travel over plain HTTP on the bakery Wi-Fi (accepted risk); revoking a device on
//! the PC is the remedy for a leaked one.

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::db::now_ms;
use crate::error::{AppResult, invalid, not_found};
use crate::models::Device;
use crate::protocol::{PairRequest, PairResponse, ROLE_MANAGER, ROLE_POS};

const PAIRING_TTL_MS: i64 = 10 * 60 * 1000;
const MAX_ATTEMPTS: i64 = 5;
const BAD_CODE: &str = "رمز الربط غير صحيح أو منتهي، اعرض رمزاً جديداً على الحاسوب";

pub fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

fn put(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", [key, value])?;
    Ok(())
}

fn clear_pairing(conn: &Connection) -> AppResult<()> {
    conn.execute(
        "DELETE FROM settings WHERE key IN ('pairing_code', 'pairing_expires_at', 'pairing_attempts')",
        [],
    )?;
    Ok(())
}

pub fn server_id(conn: &Connection) -> AppResult<String> {
    Ok(setting(conn, "server_id")?.unwrap_or_default())
}

pub fn db_epoch(conn: &Connection) -> AppResult<String> {
    Ok(setting(conn, "db_epoch")?.unwrap_or_default())
}

/// Starts (or restarts) pairing; returns the new code and when it expires. Replaces any earlier code.
pub fn start_pairing(conn: &Connection) -> AppResult<(String, i64)> {
    // 4 random bytes → 6 digits; the bias of `% 1_000_000` on 2^32 is negligible for a 10-minute code.
    let n: i64 = conn.query_row("SELECT abs(random() % 1000000)", [], |r| r.get(0))?;
    let code = format!("{n:06}");
    let expires_at = now_ms() + PAIRING_TTL_MS;
    put(conn, "pairing_code", &code)?;
    put(conn, "pairing_expires_at", &expires_at.to_string())?;
    put(conn, "pairing_attempts", "0")?;
    Ok((code, expires_at))
}

/// Pairs a device with the current code; the code is used up on success.
pub fn pair(conn: &mut Connection, req: &PairRequest) -> AppResult<PairResponse> {
    let name = req.device_name.trim();
    if name.is_empty() {
        return invalid("أدخل اسم الجهاز");
    }
    if req.role != ROLE_POS && req.role != ROLE_MANAGER {
        return invalid("نوع الجهاز غير صالح");
    }
    let tx = conn.transaction()?;
    let code = setting(&tx, "pairing_code")?;
    let expires_at: i64 = setting(&tx, "pairing_expires_at")?.and_then(|v| v.parse().ok()).unwrap_or(0);
    let Some(code) = code.filter(|_| expires_at > now_ms()) else {
        clear_pairing(&tx)?;
        tx.commit()?;
        return invalid(BAD_CODE);
    };
    if code != req.code.trim() {
        let attempts: i64 = setting(&tx, "pairing_attempts")?.and_then(|v| v.parse().ok()).unwrap_or(0) + 1;
        if attempts >= MAX_ATTEMPTS {
            clear_pairing(&tx)?;
        } else {
            put(&tx, "pairing_attempts", &attempts.to_string())?;
        }
        tx.commit()?;
        return invalid(BAD_CODE);
    }
    let token: String = tx.query_row("SELECT lower(hex(randomblob(32)))", [], |r| r.get(0))?;
    tx.execute(
        "INSERT INTO devices (name, role, token_hash, paired_at) VALUES (?1, ?2, ?3, ?4)",
        params![name, req.role, sha256_hex(&token), now_ms()],
    )?;
    let device_id = tx.last_insert_rowid();
    clear_pairing(&tx)?;
    let server_id = server_id(&tx)?;
    tx.commit()?;
    Ok(PairResponse { device_id, token, server_id })
}

/// The active device owning `token`, marked as seen now; `None` for unknown or revoked tokens.
pub fn authenticate(conn: &Connection, token: &str, app_version: Option<&str>) -> AppResult<Option<Device>> {
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM devices WHERE token_hash = ?1 AND revoked_at IS NULL",
            [sha256_hex(token)],
            |r| r.get(0),
        )
        .optional()?;
    let Some(id) = id else { return Ok(None) };
    conn.execute(
        "UPDATE devices SET last_seen_at = ?1, app_version = COALESCE(?2, app_version) WHERE id = ?3",
        params![now_ms(), app_version, id],
    )?;
    get_device(conn, id).map(Some)
}

const DEVICE_SQL: &str = "SELECT d.id, d.name, d.role, d.app_version, d.paired_at, d.last_seen_at, d.revoked_at,
       (SELECT COUNT(*) FROM sync_ops o WHERE o.device_id = d.id AND o.status = 'applied'),
       (SELECT COUNT(*) FROM sync_ops o WHERE o.device_id = d.id AND o.status = 'rejected')
     FROM devices d";

fn device_row(r: &rusqlite::Row) -> rusqlite::Result<Device> {
    Ok(Device {
        id: r.get(0)?,
        name: r.get(1)?,
        role: r.get(2)?,
        app_version: r.get(3)?,
        paired_at: r.get(4)?,
        last_seen_at: r.get(5)?,
        revoked_at: r.get(6)?,
        applied_ops: r.get(7)?,
        rejected_ops: r.get(8)?,
    })
}

fn get_device(conn: &Connection, id: i64) -> AppResult<Device> {
    conn.query_row(&format!("{DEVICE_SQL} WHERE d.id = ?1"), [id], device_row).map_err(not_found)
}

/// All devices, active first, then by pairing time.
pub fn list_devices(conn: &Connection) -> AppResult<Vec<Device>> {
    let mut stmt = conn.prepare(&format!("{DEVICE_SQL} ORDER BY d.revoked_at IS NOT NULL, d.paired_at DESC"))?;
    Ok(stmt.query_map([], device_row)?.collect::<Result<_, _>>()?)
}

/// Revokes a device: its token stops working at once. Kept in the list for its history.
pub fn revoke_device(conn: &Connection, id: i64) -> AppResult<()> {
    let n = conn.execute("UPDATE devices SET revoked_at = ?1 WHERE id = ?2 AND revoked_at IS NULL", params![now_ms(), id])?;
    if n == 0 {
        get_device(conn, id)?;
    }
    Ok(())
}

/// Most recent `last_seen_at` among active POS devices.
pub fn pos_last_seen_at(conn: &Connection) -> AppResult<Option<i64>> {
    Ok(conn.query_row(
        "SELECT MAX(last_seen_at) FROM devices WHERE role = 'pos' AND revoked_at IS NULL",
        [],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::testutil::*;

    fn req(code: &str, role: &str) -> PairRequest {
        PairRequest { code: code.into(), device_name: "تابلت الكاشير".into(), role: role.into() }
    }

    #[test]
    fn pairing_issues_a_token_once_and_revocation_stops_it() {
        let mut c = conn();
        let (code, _) = start_pairing(&c).unwrap();
        assert_eq!(code.len(), 6);
        let paired = pair(&mut c, &req(&code, "pos")).unwrap();
        assert_eq!(paired.server_id, server_id(&c).unwrap());
        assert_eq!(paired.token.len(), 64);
        // The code is used up.
        assert_eq!(err(pair(&mut c, &req(&code, "pos"))), BAD_CODE);

        let d = authenticate(&c, &paired.token, Some("0.4.0")).unwrap().unwrap();
        assert_eq!((d.id, d.role.as_str(), d.app_version.as_deref()), (paired.device_id, "pos", Some("0.4.0")));
        assert!(d.last_seen_at.is_some());
        assert_eq!(pos_last_seen_at(&c).unwrap(), d.last_seen_at);
        assert!(authenticate(&c, "not-a-token", None).unwrap().is_none());
        // The stored hash is not the token.
        let stored: String = c.query_row("SELECT token_hash FROM devices", [], |r| r.get(0)).unwrap();
        assert_ne!(stored, paired.token);

        revoke_device(&c, d.id).unwrap();
        assert!(authenticate(&c, &paired.token, None).unwrap().is_none());
        assert!(list_devices(&c).unwrap()[0].revoked_at.is_some());
        assert_eq!(pos_last_seen_at(&c).unwrap(), None);
        assert_eq!(err(revoke_device(&c, 999)), "العنصر غير موجود");
    }

    #[test]
    fn wrong_codes_expire_and_lock_the_pairing() {
        let mut c = conn();
        let (code, _) = start_pairing(&c).unwrap();
        let wrong = if code == "000000" { "111111" } else { "000000" };
        assert_eq!(err(pair(&mut c, &req(&code, "printer"))), "نوع الجهاز غير صالح");
        for _ in 0..MAX_ATTEMPTS {
            assert_eq!(err(pair(&mut c, &req(wrong, "pos"))), BAD_CODE);
        }
        // Locked after five wrong codes, even with the right one.
        assert_eq!(err(pair(&mut c, &req(&code, "pos"))), BAD_CODE);

        let (code, _) = start_pairing(&c).unwrap();
        c.execute("UPDATE settings SET value = '1' WHERE key = 'pairing_expires_at'", []).unwrap();
        assert_eq!(err(pair(&mut c, &req(&code, "manager"))), BAD_CODE);
        assert!(list_devices(&c).unwrap().is_empty());
    }
}
