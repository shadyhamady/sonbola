//! Sonbola Manager: the owner's Android phone app. Shows today's numbers and stock from the last snapshot, and
//! records daily sales, expenses, production and diesel readings, queued while the PC is unreachable.

use std::sync::Arc;

use serde_json::{Value, json};
use sonbola_client::{Client, ClientError, Config, Method, OutboxItem, Result, Status};
use sonbola_core::services::pin;
use tauri::{Manager, State};

struct Mgr(Arc<Client>);

/// Entries the phone may queue (`sonbola_core::protocol::OpBody` manager kinds).
const ENTRY_KINDS: &[&str] = &["expense", "production", "diesel_log", "daily_sale"];
/// Slows guessing, as on the PC.
const PIN_FAIL_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

// ---------- connection (same commands as the POS app; see src/device/api.ts) ----------

#[tauri::command]
fn device_status(mgr: State<Mgr>) -> Status {
    mgr.0.status()
}

#[tauri::command(async)]
fn sync_now(mgr: State<'_, Mgr>) -> Status {
    mgr.0.sync_now()
}

#[tauri::command(async)]
fn pair_qr(mgr: State<Mgr>, text: String, device_name: String) -> Result<()> {
    let qr = sonbola_client::parse_qr(&text)?;
    mgr.0.pair(&qr.hosts, qr.port, &qr.code, Some(&qr.server_id), &device_name)
}

#[tauri::command(async)]
fn pair_manual(mgr: State<Mgr>, host: String, port: u16, code: String, device_name: String) -> Result<()> {
    mgr.0.pair(&[host], port, &code, None, &device_name)
}

#[tauri::command]
fn unpair(mgr: State<Mgr>, discard_outbox: bool) -> Result<()> {
    mgr.0.unpair(discard_outbox)
}

#[tauri::command]
fn outbox(mgr: State<Mgr>) -> Result<Vec<OutboxItem>> {
    mgr.0.outbox()
}

#[tauri::command]
fn discard_op(mgr: State<Mgr>, seq: i64) -> Result<()> {
    mgr.0.discard(seq)
}

#[tauri::command]
fn resolve_epoch(mgr: State<Mgr>, send: bool) -> Result<()> {
    mgr.0.resolve_epoch(send)
}

// ---------- data ----------

/// Same shape as the desktop's `get_settings`, so the shared `useSettings` / `useMoney` hooks work unchanged.
#[tauri::command]
fn get_settings(mgr: State<Mgr>) -> Result<Value> {
    Ok(mgr.0.snapshot()?.map(|(v, _)| v["settings"].clone()).unwrap_or_else(|| {
        json!({ "bakeryName": "", "currencySymbol": "", "currencyDecimals": 0, "isConfigured": false,
                "isDemo": false, "pinEnabled": false, "tankCapacityL": 0, "dieselIngredientId": null,
                "defaultBakerId": null })
    }))
}

/// The last manager snapshot from the PC (without the PIN hash) and when it was pulled.
#[tauri::command]
fn manager_view(mgr: State<Mgr>) -> Result<Value> {
    Ok(match mgr.0.snapshot()? {
        Some((mut v, at)) => {
            let pin_enabled = !v["pin"].is_null();
            if let Some(o) = v.as_object_mut() {
                o.remove("pin");
            }
            json!({ "syncedAt": at, "pinEnabled": pin_enabled, "data": v })
        }
        None => json!({ "syncedAt": null, "pinEnabled": false, "data": null }),
    })
}

/// Checks the management PIN against the hash last synced from the PC, so unlocking works offline.
/// True when the PC has no PIN.
#[tauri::command(async)]
fn verify_pin(mgr: State<'_, Mgr>, pin: String) -> Result<bool> {
    let Some((v, _)) = mgr.0.snapshot()? else { return Ok(true) };
    let (Some(salt), Some(hash)) = (v["pin"]["salt"].as_str(), v["pin"]["hash"].as_str()) else {
        return Ok(true);
    };
    let ok = pin::matches(salt, hash, &pin);
    if !ok {
        std::thread::sleep(PIN_FAIL_DELAY);
    }
    Ok(ok)
}

/// Queues a new entry; the PC validates it when it arrives (rejections show in the log tab).
#[tauri::command]
fn enqueue_entry(mgr: State<Mgr>, kind: String, data: Value) -> Result<String> {
    if !ENTRY_KINDS.contains(&kind.as_str()) {
        return Err(ClientError::Invalid("نوع إدخال غير صالح".into()));
    }
    mgr.0.enqueue(&kind, data)
}

#[tauri::command(async)]
fn production_preview(mgr: State<'_, Mgr>, input: Value) -> Result<Value> {
    mgr.0.request(Method::Post, "/api/manager/production-preview", Some(&input))
}

#[tauri::command(async)]
fn update_daily_sale(mgr: State<'_, Mgr>, id: i64, input: Value) -> Result<()> {
    mgr.0.request(Method::Put, &format!("/api/manager/daily-sales/{id}"), Some(&input))?;
    mgr.0.sync_now();
    Ok(())
}

#[tauri::command(async)]
fn delete_daily_sale(mgr: State<'_, Mgr>, id: i64) -> Result<()> {
    mgr.0.request(Method::Delete, &format!("/api/manager/daily-sales/{id}"), None)?;
    mgr.0.sync_now();
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let version = app.package_info().version.to_string();
            let client = Arc::new(Client::open(Config::new(dir.join("manager.db"), "manager", &version))?);
            client.start();
            app.manage(Mgr(client));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            device_status,
            sync_now,
            pair_qr,
            pair_manual,
            unpair,
            outbox,
            discard_op,
            resolve_epoch,
            get_settings,
            manager_view,
            verify_pin,
            enqueue_entry,
            production_preview,
            update_daily_sale,
            delete_daily_sale
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
