//! Applying operations queued on devices, and the snapshots devices pull.

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::now_ms;
use crate::error::{AppError, AppResult};
use crate::models::*;
use crate::protocol::*;
use crate::services::{catalog, devices, diesel, expenses, production, reports, sales, settings, shifts, staff};

/// Applies `ops` in order for `device`. Each operation runs in its own transaction together with its
/// `sync_ops` record, so it is applied exactly once even if the device resends it after a lost response.
///
/// A business-rule failure (`Validation`, `NotFound`) rejects that operation, is recorded, and the next one
/// still runs. Any other error (database, I/O) stops the batch and is returned, so the device retries later
/// from that operation.
pub fn apply_ops(conn: &mut Connection, device: &Device, ops: Vec<Op>) -> AppResult<Vec<OpResult>> {
    let mut results = Vec::with_capacity(ops.len());
    for op in ops {
        if let Some(done) = recorded(conn, &op.uuid)? {
            results.push(done);
            continue;
        }
        let kind = op.body.kind();
        let outcome = if op.body.role() != device.role {
            Err(AppError::Validation("هذه العملية غير مسموحة لهذا الجهاز".into()))
        } else {
            let tx = conn.transaction()?;
            match apply(&tx, device.id, op.body) {
                Ok(id) => {
                    record(&tx, &op.uuid, device.id, kind, Ok(id))?;
                    tx.commit()?;
                    Ok(id)
                }
                Err(e) => Err(e), // tx dropped: rolled back
            }
        };
        let result = match outcome {
            Ok(id) => OpResult { uuid: op.uuid, status: "applied".into(), error: None, result_id: Some(id) },
            Err(e @ (AppError::Validation(_) | AppError::NotFound)) => {
                let msg = e.to_string();
                record(conn, &op.uuid, device.id, kind, Err(&msg))?;
                OpResult { uuid: op.uuid, status: "rejected".into(), error: Some(msg), result_id: None }
            }
            Err(e) => return Err(e),
        };
        results.push(result);
    }
    Ok(results)
}

fn apply(tx: &Connection, device_id: i64, body: OpBody) -> AppResult<i64> {
    Ok(match body {
        OpBody::OpenShift(i) => shifts::open_shift_from_device(tx, device_id, i)?.id,
        OpBody::Sale(i) => sales::apply_pos_sale(tx, device_id, i)?.id,
        OpBody::VoidSale(i) => {
            let uuid = i.uuid.clone();
            sales::void_sale_by_uuid(tx, i)?;
            tx.query_row("SELECT id FROM sales WHERE uuid = ?1", [uuid], |r| r.get(0))?
        }
        OpBody::CloseShift(i) => shifts::close_shift_by_uuid(tx, i)?.shift.id,
        OpBody::Expense(i) => expenses::create_expense(tx, i)?,
        OpBody::Production(i) => production::record_production_in(tx, i)?,
        OpBody::DieselLog(i) => diesel::create_diesel_log_in(tx, i)?,
        // Queued entries are always new; editing needs a connection.
        OpBody::DailySale(i) => sales::create_daily_sale(tx, DailySaleInput { id: None, ..i })?,
    })
}

fn recorded(conn: &Connection, uuid: &str) -> AppResult<Option<OpResult>> {
    Ok(conn
        .query_row("SELECT status, error, result_id FROM sync_ops WHERE uuid = ?1", [uuid], |r| {
            Ok(OpResult { uuid: uuid.to_string(), status: r.get(0)?, error: r.get(1)?, result_id: r.get(2)? })
        })
        .optional()?)
}

fn record(conn: &Connection, uuid: &str, device_id: i64, kind: &str, outcome: Result<i64, &str>) -> AppResult<()> {
    let (status, error, id) = match outcome {
        Ok(id) => ("applied", None, Some(id)),
        Err(msg) => ("rejected", Some(msg), None),
    };
    conn.execute(
        "INSERT INTO sync_ops (uuid, device_id, kind, status, error, result_id, received_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![uuid, device_id, kind, status, error, id, now_ms()],
    )?;
    Ok(())
}

pub fn hello(conn: &Connection, app_version: &str) -> AppResult<Hello> {
    Ok(Hello {
        server_id: devices::server_id(conn)?,
        api_version: API_VERSION,
        app_version: app_version.to_string(),
        db_epoch: devices::db_epoch(conn)?,
        server_time: now_ms(),
    })
}

fn open_shift_summary(conn: &Connection) -> AppResult<Option<ShiftSummary>> {
    shifts::get_open_shift(conn)?.map(|s| shifts::shift_summary(conn, s.id)).transpose()
}

pub fn pos_snapshot(conn: &Connection) -> AppResult<PosSnapshot> {
    Ok(PosSnapshot {
        db_epoch: devices::db_epoch(conn)?,
        settings: settings::get_settings(conn)?,
        categories: catalog::list_product_categories(conn)?,
        products: catalog::list_products(conn, false)?.into_iter().filter(|p| p.price_milli > 0).collect(),
        shift_sales: match shifts::get_open_shift(conn)? {
            Some(s) => sales::list_shift_sales(conn, s.id)?,
            None => vec![],
        },
        open_shift: open_shift_summary(conn)?,
    })
}

/// The PC's local day `[from, to)` in ms.
pub fn today_range(conn: &Connection) -> AppResult<Range> {
    Ok(conn.query_row(
        "SELECT CAST(strftime('%s', date('now','localtime'), 'utc') AS INTEGER) * 1000,
                CAST(strftime('%s', date('now','localtime','+1 day'), 'utc') AS INTEGER) * 1000",
        [],
        |r| Ok(Range { from: r.get(0)?, to: r.get(1)? }),
    )?)
}

pub fn manager_snapshot(conn: &Connection) -> AppResult<ManagerSnapshot> {
    let today = today_range(conn)?;
    let month_ago = Range { from: today.to - 30 * 24 * 3600 * 1000, to: today.to };
    let setting = |k: &str| -> AppResult<Option<String>> {
        Ok(conn.query_row("SELECT value FROM settings WHERE key = ?1", [k], |r| r.get(0)).optional()?)
    };
    let pin = match (setting("pin_salt")?, setting("pin_hash")?) {
        (Some(salt), Some(hash)) => Some(PinHash { salt, hash }),
        _ => None,
    };
    let products = catalog::list_products(conn, false)?;
    let recipes = products
        .iter()
        .map(|p| Ok(ProductRecipe { product_id: p.id, lines: catalog::get_recipe(conn, p.id)? }))
        .collect::<AppResult<_>>()?;
    Ok(ManagerSnapshot {
        db_epoch: devices::db_epoch(conn)?,
        server_time: now_ms(),
        settings: settings::get_settings(conn)?,
        today: reports::period_report(conn, today)?,
        open_shift: open_shift_summary(conn)?,
        pos_last_seen_at: devices::pos_last_seen_at(conn)?,
        dashboard: reports::dashboard_snapshot(conn)?,
        recipes,
        products,
        production_staff: staff::list_staff(conn, false)?.into_iter().filter(|s| s.pay_type == "production").collect(),
        expense_categories: expenses::list_expense_categories(conn)?,
        ingredients: catalog::list_ingredients(conn, false)?,
        daily_sales: sales::list_daily_sales(conn, month_ago)?,
        pin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::testutil::*;

    fn device(c: &mut Connection, role: &str) -> Device {
        let (code, _) = devices::start_pairing(c).unwrap();
        let p = devices::pair(c, &PairRequest { code, device_name: role.into(), role: role.into() }).unwrap();
        devices::authenticate(c, &p.token, None).unwrap().unwrap()
    }

    fn op(uuid: &str, json: serde_json::Value) -> Op {
        let mut v = json;
        v["uuid"] = uuid.into();
        serde_json::from_value(v).unwrap()
    }

    fn sale_op(uuid: &str, shift: &str, product_id: i64, qty: f64) -> Op {
        op(
            uuid,
            serde_json::json!({ "kind": "sale", "data": {
                "uuid": uuid, "shiftUuid": shift, "soldAt": 1_000,
                "items": [{ "productId": product_id, "qty": qty, "unitPriceMilli": 2000 }] } }),
        )
    }

    fn statuses(r: &[OpResult]) -> Vec<&str> {
        r.iter().map(|r| r.status.as_str()).collect()
    }

    #[test]
    fn ops_apply_once_reject_by_rule_and_continue() {
        let mut c = conn();
        let f = fixture(&mut c);
        produce(&mut c, f.product_id, 30.0, vec![f.ahmad, f.salem], "2025-03-02 08:00");
        let pos = device(&mut c, "pos");
        let manager = device(&mut c, "manager");

        let batch = vec![
            op("o1", serde_json::json!({ "kind": "open_shift", "data": { "uuid": "s1", "openedAt": 500, "openingCashMilli": 1000 } })),
            sale_op("a", "s1", f.product_id, 3.0),
            sale_op("bad", "nope", f.product_id, 1.0),
            sale_op("b", "s1", f.product_id, 2.0),
            op("v", serde_json::json!({ "kind": "void_sale", "data": { "uuid": "a", "voidedAt": 2_000 } })),
        ];
        let first = apply_ops(&mut c, &pos, batch.clone()).unwrap();
        assert_eq!(statuses(&first), ["applied", "applied", "rejected", "applied", "applied"]);
        assert_eq!(first[2].error.as_deref(), Some("الوردية غير موجودة"));
        assert_eq!(product(&c, "خبز عربي").stock_qty, 28.0);

        // The response was lost; the tablet resends everything: same results, nothing applied twice.
        let again = apply_ops(&mut c, &pos, batch).unwrap();
        assert_eq!(again, first);
        assert_eq!(sales::list_sales(&c, Range::all()).unwrap().len(), 2);
        assert_eq!(product(&c, "خبز عربي").stock_qty, 28.0);

        // Roles: the phone cannot sell, the tablet cannot record expenses.
        let r = apply_ops(&mut c, &manager, vec![sale_op("m1", "s1", f.product_id, 1.0)]).unwrap();
        assert_eq!(r[0].error.as_deref(), Some("هذه العملية غير مسموحة لهذا الجهاز"));
        let elec = id_of(&c, "expense_categories", "كهرباء");
        let expense = |uuid: &str| {
            op(uuid, serde_json::json!({ "kind": "expense", "data": {
                "categoryId": elec, "amountMilli": 500, "method": "cash",
                "spentAt": 1_500, "paidFromDrawer": true } }))
        };
        assert_eq!(statuses(&apply_ops(&mut c, &pos, vec![expense("p1")]).unwrap()), ["rejected"]);

        // A drawer expense from the phone lands in the tablet's open shift; closing recomputes expected cash.
        assert_eq!(statuses(&apply_ops(&mut c, &manager, vec![expense("e1")]).unwrap()), ["applied"]);
        let close = op("c", serde_json::json!({ "kind": "close_shift", "data": {
            "uuid": "s1", "closedAt": 3_000, "countedCashMilli": 4500 } }));
        apply_ops(&mut c, &pos, vec![close]).unwrap();
        let shift = shifts::list_shifts(&c, Range::all()).unwrap().remove(0);
        assert_eq!((shift.expected_cash_milli, shift.shift.closed_at), (1000 + 4000 - 500, Some(3_000)));

        let listed = devices::list_devices(&c).unwrap();
        let tablet = listed.iter().find(|d| d.id == pos.id).unwrap();
        assert_eq!((tablet.applied_ops, tablet.rejected_ops), (5, 2));
    }

    #[test]
    fn rejected_op_leaves_no_partial_writes() {
        let mut c = conn();
        let input = base_settings(&c);
        settings::save_settings(&mut c, input).unwrap();
        let manager = device(&mut c, "manager");
        let log = |uuid: &str, date: &str, reading: f64| {
            op(uuid, serde_json::json!({ "kind": "diesel_log", "data": { "logDate": date, "tankReadingL": reading } }))
        };
        let r = apply_ops(&mut c, &manager, vec![log("d1", "2025-03-02", 100.0), log("d2", "2025-03-01", 90.0)]).unwrap();
        assert_eq!(statuses(&r), ["applied", "rejected"]);
        assert_eq!(r[1].error.as_deref(), Some("يجب أن يكون التاريخ بعد آخر قراءة"));
        let n: i64 = c.query_row("SELECT COUNT(*) FROM diesel_logs", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);

        let day = op("ds", serde_json::json!({ "kind": "daily_sale", "data": {
            "id": 99, "saleDate": "2025-03-05", "cashMilli": 0, "cardMilli": 4000, "onlineMilli": 0, "otherMilli": 0 } }));
        assert_eq!(statuses(&apply_ops(&mut c, &manager, vec![day]).unwrap()), ["applied"]);
        assert_eq!(sales::list_daily_sales(&c, Range::all()).unwrap()[0].card_milli, 4000);
    }

    #[test]
    fn snapshots() {
        let mut c = conn();
        let f = fixture(&mut c);
        shifts::open_shift(&c, OpenShiftInput { opening_cash_milli: 700 }).unwrap();
        let pos = pos_snapshot(&c).unwrap();
        // Only priced products are sellable: the fixture's bread, not the unpriced seeds.
        assert_eq!(pos.products.iter().map(|p| p.id).collect::<Vec<_>>(), [f.product_id]);
        assert_eq!(pos.open_shift.unwrap().shift.opening_cash_milli, 700);
        assert_eq!(pos.db_epoch.len(), 32);

        let m = manager_snapshot(&c).unwrap();
        assert!(m.pin.is_none());
        assert_eq!(m.production_staff.len(), 3); // رئيس الخبازين, أحمد, سالم
        let today = today_range(&c).unwrap();
        assert_eq!(today.to - today.from, 24 * 3600 * 1000);
        assert!(today.from <= m.server_time && m.server_time < today.to);
    }
}
