//! Client against the real PC server (`sonbola_lib::server::router`) on 127.0.0.1.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use sonbola_core::models::SettingsInput;
use sonbola_core::services::{devices, settings, sync};

use super::*;

struct Pc {
    db: Arc<Mutex<Connection>>,
    port: u16,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Pc {
    fn new() -> Pc {
        let conn = sonbola_core::db::open_in_memory().unwrap();
        let mut conn = conn;
        let id = |c: &Connection, table: &str, name: &str| -> i64 {
            c.query_row(&format!("SELECT id FROM {table} WHERE name = ?1"), [name], |r| r.get(0)).unwrap()
        };
        let input = SettingsInput {
            bakery_name: "سنبلة".into(),
            currency_symbol: "ل.س".into(),
            currency_decimals: 0,
            diesel_ingredient_id: Some(id(&conn, "ingredients", "ديزل")),
            tank_capacity_l: 1000.0,
            default_baker_id: None,
        };
        settings::save_settings(&mut conn, input).unwrap();
        conn.execute("UPDATE products SET price_milli = 2000 WHERE name = 'صمون'", []).unwrap();
        let mut pc = Pc { db: Arc::new(Mutex::new(conn)), port: 0, stop: None, thread: None };
        pc.start();
        pc
    }

    /// Serves on the same port as before (a fresh one the first time).
    fn start(&mut self) {
        let shared = Arc::new(sonbola_lib::server::Shared {
            db: self.db.clone(),
            app_version: "9.9.9".into(),
            on_change: Box::new(|| {}),
        });
        let std_listener = std::net::TcpListener::bind(("127.0.0.1", self.port)).unwrap();
        std_listener.set_nonblocking(true).unwrap();
        self.port = std_listener.local_addr().unwrap().port();
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        self.stop = Some(tx);
        self.thread = Some(std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            rt.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(std_listener).unwrap();
                axum::serve(listener, sonbola_lib::server::router(shared))
                    .with_graceful_shutdown(async {
                        let _ = rx.await;
                    })
                    .await
                    .unwrap();
            });
        }));
    }

    fn stop(&mut self) {
        let _ = self.stop.take().unwrap().send(());
        self.thread.take().unwrap().join().unwrap();
    }

    fn code(&self) -> String {
        devices::start_pairing(&self.db.lock().unwrap()).unwrap().0
    }

    fn count(&self, table: &str) -> i64 {
        self.db.lock().unwrap().query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }

    fn product_id(&self) -> i64 {
        self.db.lock().unwrap().query_row("SELECT id FROM products WHERE name = 'صمون'", [], |r| r.get(0)).unwrap()
    }
}

fn temp_db(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sonbola-client-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("device.db")
}

fn config(path: &PathBuf, role: &'static str) -> Config {
    Config { discovery: false, ..Config::new(path.clone(), role, "9.9.9") }
}

fn paired(pc: &Pc, path: &PathBuf, role: &'static str) -> Client {
    let client = Client::open(config(path, role)).unwrap();
    client.pair(&["127.0.0.1".into()], pc.port, &pc.code(), None, "تابلت").unwrap();
    client
}

fn open_shift(c: &Client, shift: &str) {
    c.enqueue("open_shift", json!({ "uuid": shift, "openedAt": 1_000, "openingCashMilli": 0 })).unwrap();
}

fn sale(c: &Client, shift: &str, product_id: i64) -> String {
    let sale = new_uuid();
    c.enqueue(
        "sale",
        json!({ "uuid": sale, "shiftUuid": shift, "soldAt": 2_000,
                "items": [{ "productId": product_id, "qty": 1, "unitPriceMilli": 2000 }] }),
    )
    .unwrap();
    sale
}

#[test]
fn qr_codes() {
    let qr = parse_qr(r#"{"v":1,"serverId":"abc","hosts":["192.168.1.20"],"port":47123,"code":"123456"}"#).unwrap();
    assert_eq!((qr.server_id.as_str(), qr.hosts.len(), qr.code.as_str()), ("abc", 1, "123456"));
    assert!(parse_qr("https://example.com").is_err());
    assert!(parse_qr(r#"{"v":2,"serverId":"abc","hosts":[],"port":1,"code":"1"}"#).is_err());
}

#[test]
fn pair_sync_push_and_pull() {
    let pc = Pc::new();
    let path = temp_db("flow");
    let client = paired(&pc, &path, "pos");
    // A QR code from another PC is refused.
    let other = Client::open(config(&temp_db("flow-other"), "pos")).unwrap();
    assert!(other.pair(&["127.0.0.1".into()], pc.port, &pc.code(), Some("someone-else"), "x").is_err());

    let s = client.sync_now();
    assert!(s.online && s.paired && s.problem.is_none() && !s.clock_warning);
    let (snap, _) = client.snapshot().unwrap().unwrap();
    assert_eq!(snap["products"].as_array().unwrap().len(), 1);
    assert!(snap["openShift"].is_null());

    open_shift(&client, "s1");
    sale(&client, "s1", pc.product_id());
    assert_eq!(client.status().pending, 2);
    let s = client.sync_now();
    assert_eq!((s.pending, s.rejected), (0, 0));
    assert_eq!(pc.count("sales"), 1);
    let (snap, _) = client.snapshot().unwrap().unwrap();
    assert_eq!(snap["openShift"]["salesTotalMilli"], 2000);
}

#[test]
fn offline_outbox_survives_restart_and_resends_without_duplicates() {
    let mut pc = Pc::new();
    let path = temp_db("offline");
    let client = paired(&pc, &path, "pos");
    client.sync_now();
    pc.stop();

    open_shift(&client, "s1");
    sale(&client, "s1", pc.product_id());
    let s = client.sync_now();
    assert!(!s.online);
    assert_eq!(s.pending, 2);

    // The app is killed and reopened: the outbox is still there, in order.
    drop(client);
    let client = Client::open(config(&path, "pos")).unwrap();
    let outbox = client.outbox().unwrap();
    assert_eq!(outbox.iter().map(|i| i.kind.as_str()).collect::<Vec<_>>(), ["open_shift", "sale"]);

    // The PC had applied the first op but its response was lost.
    {
        let mut db = pc.db.lock().unwrap();
        let device = devices::list_devices(&db).unwrap().remove(0);
        let first: sonbola_core::protocol::Op = serde_json::from_value(
            json!({ "uuid": outbox[0].uuid, "kind": outbox[0].kind, "data": outbox[0].data }),
        )
        .unwrap();
        sync::apply_ops(&mut db, &device, vec![first]).unwrap();
    }
    pc.start();
    let s = client.sync_now();
    assert!(s.online);
    assert_eq!(s.pending, 0);
    assert_eq!((pc.count("shifts"), pc.count("sales")), (1, 1));
}

#[test]
fn rejected_ops_stay_visible_and_later_ops_still_apply() {
    let pc = Pc::new();
    let client = paired(&pc, &temp_db("rejected"), "pos");
    sale(&client, "no-such-shift", pc.product_id());
    open_shift(&client, "s1");
    let s = client.sync_now();
    assert_eq!((s.pending, s.rejected), (0, 1));
    assert_eq!(pc.count("shifts"), 1);
    let rejected = client.outbox().unwrap().remove(0);
    assert_eq!(rejected.error.as_deref(), Some("الوردية غير موجودة"));
    client.discard(rejected.seq).unwrap();
    assert_eq!(client.status().rejected, 0);
}

#[test]
fn revoked_device_must_pair_again_and_keeps_its_outbox() {
    let pc = Pc::new();
    let path = temp_db("revoked");
    let client = paired(&pc, &path, "manager");
    let id = devices::list_devices(&pc.db.lock().unwrap()).unwrap()[0].id;
    devices::revoke_device(&pc.db.lock().unwrap(), id).unwrap();
    client.enqueue("daily_sale", json!({ "saleDate": "2025-03-05", "cashMilli": 0, "cardMilli": 4000,
        "onlineMilli": 0, "otherMilli": 0 })).unwrap();

    let s = client.sync_now();
    assert_eq!(s.problem, Some(Problem::Unpaired));
    assert_eq!(s.pending, 1);
    assert!(client.unpair(false).is_err(), "unpairing would lose the waiting entry");

    client.pair(&["127.0.0.1".into()], pc.port, &pc.code(), None, "هاتف المدير").unwrap();
    let s = client.sync_now();
    assert_eq!((s.problem, s.pending), (None, 0));
    assert_eq!(pc.count("daily_sales"), 1);
}

#[test]
fn api_mismatch_blocks_pushing() {
    let pc = Pc::new();
    let path = temp_db("api");
    drop(paired(&pc, &path, "pos"));
    let newer = Client::open(Config { api_version: API_VERSION + 1, ..config(&path, "pos") }).unwrap();
    open_shift(&newer, "s1");
    let s = newer.sync_now();
    assert_eq!(s.problem, Some(Problem::UpdateRequired { app_version: "9.9.9".into() }));
    assert_eq!(s.pending, 1);
    assert_eq!(pc.count("shifts"), 0);
}

#[test]
fn replaced_pc_data_holds_waiting_ops_until_the_user_decides() {
    let pc = Pc::new();
    let client = paired(&pc, &temp_db("epoch"), "pos");
    client.sync_now();
    open_shift(&client, "s1");
    // The PC imports a backup before the op arrives.
    pc.db.lock().unwrap().execute("UPDATE settings SET value = 'new-epoch' WHERE key = 'db_epoch'", []).unwrap();

    let s = client.sync_now();
    assert_eq!((s.problem.clone(), s.pending), (Some(Problem::EpochChanged), 1));
    assert_eq!(pc.count("shifts"), 0);
    // Still held on the next cycle.
    assert_eq!(client.sync_now().problem, Some(Problem::EpochChanged));

    client.resolve_epoch(true).unwrap();
    let s = client.sync_now();
    assert_eq!((s.problem, s.pending), (None, 0));
    assert_eq!(pc.count("shifts"), 1);
}
