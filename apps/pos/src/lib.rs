//! Sonbola POS: the Android tablet app. Sells and runs cash-drawer shifts, works offline, and syncs with the PC
//! through `sonbola_client`. Commands read the local view (`view.rs`) and queue operations.

mod view;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sonbola_client::{Client, ClientError, Config, OutboxItem, Result, Status};
use tauri::{Manager, State};

use view::{LocalSale, ShiftView};

struct Pos(Arc<Client>);

fn invalid<T>(msg: &str) -> Result<T> {
    Err(ClientError::Invalid(msg.to_string()))
}

fn local(c: &Client) -> Result<(Option<(Value, i64)>, view::Local)> {
    let (snapshot, ops) = c.local_state()?;
    let local = view::build(snapshot.as_ref().map(|(v, _)| v), &ops);
    Ok((snapshot, local))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------- connection ----------

#[tauri::command]
fn device_status(pos: State<Pos>) -> Status {
    pos.0.status()
}

#[tauri::command(async)]
fn sync_now(pos: State<'_, Pos>) -> Status {
    pos.0.sync_now()
}

#[tauri::command(async)]
fn pair_qr(pos: State<Pos>, text: String, device_name: String) -> Result<()> {
    let qr = sonbola_client::parse_qr(&text)?;
    pos.0.pair(&qr.hosts, qr.port, &qr.code, Some(&qr.server_id), &device_name)
}

#[tauri::command(async)]
fn pair_manual(pos: State<Pos>, host: String, port: u16, code: String, device_name: String) -> Result<()> {
    pos.0.pair(&[host], port, &code, None, &device_name)
}

#[tauri::command]
fn unpair(pos: State<Pos>, discard_outbox: bool) -> Result<()> {
    pos.0.unpair(discard_outbox)
}

#[tauri::command]
fn outbox(pos: State<Pos>) -> Result<Vec<OutboxItem>> {
    pos.0.outbox()
}

#[tauri::command]
fn discard_op(pos: State<Pos>, seq: i64) -> Result<()> {
    pos.0.discard(seq)
}

#[tauri::command]
fn resolve_epoch(pos: State<Pos>, send: bool) -> Result<()> {
    pos.0.resolve_epoch(send)
}

// ---------- data ----------

/// Same shape as the desktop's `get_settings`, so the shared `useSettings` / `useMoney` hooks work unchanged.
#[tauri::command]
fn get_settings(pos: State<Pos>) -> Result<Value> {
    let snapshot = pos.0.snapshot()?;
    Ok(snapshot.map(|(v, _)| v["settings"].clone()).unwrap_or_else(|| {
        json!({ "bakeryName": "", "currencySymbol": "", "currencyDecimals": 0, "isConfigured": false,
                "isDemo": false, "pinEnabled": false, "tankCapacityL": 0, "dieselIngredientId": null,
                "defaultBakerId": null })
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PosView {
    /// When the snapshot was pulled (device ms); `None` before the first sync.
    synced_at: Option<i64>,
    categories: Value,
    products: Vec<Value>,
    shift: Option<ShiftView>,
    /// Sales of the current shift, newest first.
    sales: Vec<LocalSale>,
}

#[tauri::command]
fn pos_view(pos: State<Pos>) -> Result<PosView> {
    let (snapshot, mut local) = local(&pos.0)?;
    local.sales.reverse();
    Ok(PosView {
        synced_at: snapshot.as_ref().map(|(_, at)| *at),
        categories: snapshot.map(|(v, _)| v["categories"].clone()).unwrap_or(Value::Array(vec![])),
        products: local.products,
        shift: local.shift,
        sales: local.sales,
    })
}

#[tauri::command]
fn open_shift(pos: State<Pos>, opening_cash_milli: i64) -> Result<()> {
    if opening_cash_milli < 0 {
        return invalid("قيمة غير صالحة");
    }
    if local(&pos.0)?.1.shift.is_some() {
        return invalid("توجد وردية مفتوحة بالفعل");
    }
    let data = json!({ "uuid": sonbola_client::new_uuid(), "openedAt": now_ms(), "openingCashMilli": opening_cash_milli });
    pos.0.enqueue("open_shift", data).map(|_| ())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CartLine {
    product_id: i64,
    /// In the product's unit; fractional for weight/volume units.
    qty: f64,
}

#[tauri::command]
fn create_sale(pos: State<Pos>, items: Vec<CartLine>) -> Result<LocalSale> {
    let (_, local) = local(&pos.0)?;
    let Some(shift) = local.shift else {
        return invalid("افتح وردية قبل البيع");
    };
    let mut merged: BTreeMap<i64, f64> = BTreeMap::new();
    for l in &items {
        if !(l.qty > 0.0) || !l.qty.is_finite() {
            return invalid("قيمة غير صالحة");
        }
        *merged.entry(l.product_id).or_default() += l.qty;
    }
    if merged.is_empty() {
        return invalid("السلة فارغة");
    }
    let mut lines = Vec::with_capacity(merged.len());
    for (product_id, qty) in merged {
        let product = local.products.iter().find(|p| p["id"].as_i64() == Some(product_id));
        let Some(p) = product.filter(|p| p["priceMilli"].as_i64().unwrap_or(0) > 0) else {
            return invalid("منتج غير متاح للبيع");
        };
        // Count units (pieces, packs, trays) sell whole; weights and volumes to the gram/millilitre.
        let counted = matches!(p["unit"].as_str(), None | Some("pcs" | "pack" | "tray"));
        let qty = (qty * 1000.0).round() / 1000.0;
        if counted && qty.fract() != 0.0 {
            return invalid("الكمية يجب أن تكون عدداً صحيحاً");
        }
        lines.push(view::SaleLine {
            product_id,
            name: p["name"].as_str().unwrap_or_default().to_string(),
            qty,
            unit_price_milli: p["priceMilli"].as_i64().unwrap_or(0),
        });
    }
    let uuid = sonbola_client::new_uuid();
    let sold_at = now_ms();
    let data = json!({
        "uuid": uuid, "shiftUuid": shift.uuid, "soldAt": sold_at,
        "items": lines.iter().map(|l| json!({ "productId": l.product_id, "qty": l.qty, "unitPriceMilli": l.unit_price_milli })).collect::<Vec<_>>(),
    });
    pos.0.enqueue("sale", data)?;
    Ok(LocalSale {
        uuid: Some(uuid),
        created_at: sold_at,
        total_milli: lines.iter().map(view::line_total).sum(),
        lines,
        voided: false,
        pending: true,
    })
}

#[tauri::command]
fn void_sale(pos: State<Pos>, uuid: String) -> Result<()> {
    let (_, local) = local(&pos.0)?;
    match local.sales.iter().find(|s| s.uuid.as_deref() == Some(uuid.as_str())) {
        None => return invalid("لا يمكن إلغاء فاتورة من وردية مغلقة"),
        Some(s) if s.voided => return invalid("الفاتورة ملغاة مسبقاً"),
        Some(_) => {}
    }
    pos.0.enqueue("void_sale", json!({ "uuid": uuid, "voidedAt": now_ms() })).map(|_| ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClosedShift {
    shift: ShiftView,
    counted_cash_milli: i64,
}

#[tauri::command]
fn close_shift(pos: State<Pos>, counted_cash_milli: i64, note: Option<String>) -> Result<ClosedShift> {
    if counted_cash_milli < 0 {
        return invalid("قيمة غير صالحة");
    }
    let Some(shift) = local(&pos.0)?.1.shift else {
        return invalid("لا توجد وردية مفتوحة");
    };
    let data = json!({ "uuid": shift.uuid, "closedAt": now_ms(), "countedCashMilli": counted_cash_milli, "note": note });
    pos.0.enqueue("close_shift", data)?;
    Ok(ClosedShift { shift, counted_cash_milli })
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
            let client = Arc::new(Client::open(Config::new(dir.join("pos.db"), "pos", &version))?);
            client.start();
            app.manage(Pos(client));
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
            pos_view,
            open_shift,
            create_sale,
            void_sale,
            close_shift
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
