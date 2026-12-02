//! The tablet's local view: the last snapshot from the PC with the operations it does not include yet replayed on
//! top. This is what lets the cashier keep selling, voiding and closing while the PC is unreachable.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;
use sonbola_client::OutboxItem;

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaleLine {
    pub product_id: i64,
    pub name: String,
    /// In the product's unit; fractional for weight/volume units.
    pub qty: f64,
    pub unit_price_milli: i64,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalSale {
    /// `None` only for old sales made on the PC, which cannot be voided from the tablet.
    pub uuid: Option<String>,
    pub created_at: i64,
    pub total_milli: i64,
    pub lines: Vec<SaleLine>,
    pub voided: bool,
    /// Not yet confirmed by the PC.
    pub pending: bool,
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ShiftView {
    pub uuid: String,
    pub opened_at: i64,
    pub opening_cash_milli: i64,
    pub sale_count: i64,
    pub sales_total_milli: i64,
    /// As last known from the PC (expenses, purchases or wages paid from the drawer).
    pub drawer_payments_milli: i64,
    pub expected_cash_milli: i64,
    /// Something about this shift has not reached the PC yet; the PC recomputes the expected cash on arrival.
    pub pending: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Local {
    pub shift: Option<ShiftView>,
    /// Sales of the current shift, oldest first.
    pub sales: Vec<LocalSale>,
    /// Products from the snapshot with `stockQty` lowered by sales the snapshot does not include.
    pub products: Vec<Value>,
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// Line total rounded to whole milli, as the PC computes it.
pub fn line_total(l: &SaleLine) -> i64 {
    (l.qty * l.unit_price_milli as f64).round() as i64
}

fn server_sale(v: &Value) -> LocalSale {
    let lines = v["items"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|it| SaleLine {
                    product_id: i(&it["productId"]),
                    name: it["productName"].as_str().unwrap_or_default().to_string(),
                    qty: f(&it["qty"]),
                    unit_price_milli: i(&it["unitPriceMilli"]),
                })
                .collect()
        })
        .unwrap_or_default();
    LocalSale {
        uuid: v["uuid"].as_str().map(str::to_string),
        created_at: i(&v["createdAt"]),
        total_milli: i(&v["totalMilli"]),
        lines,
        voided: !v["voidedAt"].is_null(),
        pending: false,
    }
}

pub fn build(snapshot: Option<&Value>, ops: &[OutboxItem]) -> Local {
    let empty = Value::Null;
    let snap = snapshot.unwrap_or(&empty);
    let products: Vec<Value> = snap["products"].as_array().cloned().unwrap_or_default();
    let names: HashMap<i64, String> =
        products.iter().map(|p| (i(&p["id"]), p["name"].as_str().unwrap_or_default().to_string())).collect();

    let open = &snap["openShift"];
    let mut shift: Option<ShiftView> = (!open.is_null()).then(|| ShiftView {
        uuid: open["shift"]["uuid"].as_str().unwrap_or_default().to_string(),
        opened_at: i(&open["shift"]["openedAt"]),
        opening_cash_milli: i(&open["shift"]["openingCashMilli"]),
        sale_count: 0,
        sales_total_milli: 0,
        drawer_payments_milli: i(&open["drawerPaymentsMilli"]),
        expected_cash_milli: 0,
        pending: false,
    });
    let mut sales: Vec<LocalSale> = snap["shiftSales"].as_array().map(|s| s.iter().map(server_sale).collect()).unwrap_or_default();
    let mut stock: HashMap<i64, f64> = HashMap::new();
    // Sales the snapshot does not include, by uuid, for stock: voiding one of them only cancels its own deduction.
    let mut unreflected: HashMap<String, Vec<(i64, f64)>> = HashMap::new();

    for op in ops {
        let d = &op.data;
        match op.kind.as_str() {
            "open_shift" => {
                shift = Some(ShiftView {
                    uuid: d["uuid"].as_str().unwrap_or_default().to_string(),
                    opened_at: i(&d["openedAt"]),
                    opening_cash_milli: i(&d["openingCashMilli"]),
                    sale_count: 0,
                    sales_total_milli: 0,
                    drawer_payments_milli: 0,
                    expected_cash_milli: 0,
                    pending: true,
                });
                sales.clear();
            }
            "sale" => {
                let lines: Vec<SaleLine> = d["items"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .map(|it| {
                                let product_id = i(&it["productId"]);
                                SaleLine {
                                    product_id,
                                    name: names.get(&product_id).cloned().unwrap_or_else(|| "منتج".into()),
                                    qty: f(&it["qty"]),
                                    unit_price_milli: i(&it["unitPriceMilli"]),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for l in &lines {
                    *stock.entry(l.product_id).or_default() -= l.qty;
                }
                let uuid = d["uuid"].as_str().unwrap_or_default().to_string();
                unreflected.insert(uuid.clone(), lines.iter().map(|l| (l.product_id, l.qty)).collect());
                if shift.as_ref().is_some_and(|s| d["shiftUuid"].as_str() == Some(s.uuid.as_str())) {
                    sales.push(LocalSale {
                        uuid: Some(uuid),
                        created_at: i(&d["soldAt"]),
                        total_milli: lines.iter().map(line_total).sum(),
                        lines,
                        voided: false,
                        pending: true,
                    });
                }
            }
            "void_sale" => {
                let uuid = d["uuid"].as_str().unwrap_or_default();
                if let Some(sale) = sales.iter_mut().find(|s| s.uuid.as_deref() == Some(uuid) && !s.voided) {
                    sale.voided = true;
                    sale.pending = true;
                    // A sale the snapshot already includes was deducted on the PC: give its stock back locally.
                    let lines = unreflected
                        .get(uuid)
                        .cloned()
                        .unwrap_or_else(|| sale.lines.iter().map(|l| (l.product_id, l.qty)).collect());
                    for (product_id, qty) in lines {
                        *stock.entry(product_id).or_default() += qty;
                    }
                }
            }
            "close_shift" => {
                if shift.as_ref().is_some_and(|s| d["uuid"].as_str() == Some(s.uuid.as_str())) {
                    shift = None;
                    sales.clear();
                }
            }
            _ => {}
        }
    }

    if let Some(s) = &mut shift {
        let active = sales.iter().filter(|x| !x.voided);
        s.sale_count = active.clone().count() as i64;
        s.sales_total_milli = active.map(|x| x.total_milli).sum();
        s.expected_cash_milli = s.opening_cash_milli + s.sales_total_milli - s.drawer_payments_milli;
        s.pending = s.pending || sales.iter().any(|x| x.pending);
    }
    let products = products
        .into_iter()
        .map(|mut p| {
            if let Some(delta) = stock.get(&i(&p["id"])) {
                // Rounded to grams/millilitres so float steps do not show up as 2.9999999.
                p["stockQty"] = (((f(&p["stockQty"]) + delta) * 1000.0).round() / 1000.0).into();
            }
            p
        })
        .collect();
    Local { shift, sales, products }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn op(kind: &str, data: Value) -> OutboxItem {
        OutboxItem { seq: 0, uuid: "op".into(), kind: kind.into(), data, created_at: 0, status: "pending".into(), error: None }
    }

    fn sale(uuid: &str, shift: &str, qty: f64) -> OutboxItem {
        op("sale", json!({ "uuid": uuid, "shiftUuid": shift, "soldAt": 5,
            "items": [{ "productId": 1, "qty": qty, "unitPriceMilli": 2000 }] }))
    }

    fn snapshot() -> Value {
        json!({
            "products": [{ "id": 1, "name": "صمون", "priceMilli": 2500, "stockQty": 20 }],
            "openShift": { "shift": { "uuid": "s1", "openedAt": 1, "openingCashMilli": 1000 },
                           "drawerPaymentsMilli": 300 },
            "shiftSales": [{ "uuid": "a", "createdAt": 2, "totalMilli": 4000, "voidedAt": null,
                             "items": [{ "productId": 1, "productName": "صمون", "qty": 2, "unitPriceMilli": 2000 }] }]
        })
    }

    #[test]
    fn synced_shift_only() {
        let l = build(Some(&snapshot()), &[]);
        let s = l.shift.unwrap();
        assert_eq!((s.sale_count, s.sales_total_milli, s.expected_cash_milli, s.pending), (1, 4000, 4700, false));
        assert_eq!(l.products[0]["stockQty"], 20.0);
    }

    #[test]
    fn offline_sales_and_voids_on_top_of_the_snapshot() {
        let ops = [
            sale("b", "s1", 3.0),
            op("void_sale", json!({ "uuid": "a", "voidedAt": 6 })), // synced sale: stock back on the tablet
            sale("c", "s1", 1.0),
            op("void_sale", json!({ "uuid": "c", "voidedAt": 7 })), // unsynced sale: its deduction is undone
        ];
        let l = build(Some(&snapshot()), &ops);
        let s = l.shift.unwrap();
        assert_eq!((s.sale_count, s.sales_total_milli, s.expected_cash_milli, s.pending), (1, 6000, 6700, true));
        assert_eq!(l.products[0]["stockQty"], 19.0);
        assert_eq!(l.sales.iter().map(|x| (x.uuid.as_deref().unwrap(), x.voided)).collect::<Vec<_>>(),
            [("a", true), ("b", false), ("c", true)]);
        assert_eq!(l.sales[1].lines[0].name, "صمون");
    }

    #[test]
    fn close_and_reopen_offline() {
        let ops = [
            sale("b", "s1", 1.0),
            op("close_shift", json!({ "uuid": "s1", "closedAt": 9, "countedCashMilli": 0 })),
            op("open_shift", json!({ "uuid": "s2", "openedAt": 10, "openingCashMilli": 500 })),
            sale("d", "s2", 2.0),
        ];
        let l = build(Some(&snapshot()), &ops);
        let s = l.shift.unwrap();
        assert_eq!((s.uuid.as_str(), s.sales_total_milli, s.drawer_payments_milli, s.expected_cash_milli), ("s2", 4000, 0, 4500));
        assert_eq!(l.sales.len(), 1);
        assert_eq!(l.products[0]["stockQty"], 17.0);
    }

    #[test]
    fn weighed_sales_keep_fractions() {
        let snap = json!({
            "products": [{ "id": 1, "name": "كعك", "priceMilli": 30000, "stockQty": 5.0, "unit": "kg" }],
            "openShift": { "shift": { "uuid": "s1", "openedAt": 1, "openingCashMilli": 0 }, "drawerPaymentsMilli": 0 },
            "shiftSales": []
        });
        let l = build(Some(&snap), &[sale("b", "s1", 0.75), sale("c", "s1", 0.333)]);
        // Charged at the tablet's price (2000/kg in the op), each line rounded to whole milli.
        assert_eq!(l.sales.iter().map(|x| x.total_milli).collect::<Vec<_>>(), [1500, 666]);
        assert_eq!(l.shift.unwrap().sales_total_milli, 2166);
        assert_eq!(l.products[0]["stockQty"], 3.917);
    }

    #[test]
    fn nothing_pulled_yet() {
        let l = build(None, &[]);
        assert!(l.shift.is_none() && l.products.is_empty());
    }
}
