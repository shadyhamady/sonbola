//! Device side of Sonbola sync, shared by the POS tablet and manager phone apps.
//!
//! The PC is the source of truth. A device keeps the last snapshot it pulled and an outbox of operations it has
//! not yet delivered. A sync cycle: `hello` (find the PC, check versions and the data epoch) → push the outbox in
//! order → pull a fresh snapshot. Operations carry a uuid, so resending after a lost response never applies them
//! twice on the PC. Everything here is blocking; apps run `start` on a background thread and call the rest from
//! Tauri commands.

mod error;
mod net;
mod store;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};
use sonbola_core::protocol::{API_VERSION, Hello, OpsResponse, PairResponse, PairingQr, ROLE_POS};

pub use error::{ClientError, Result};
pub use net::Method;
pub use store::OutboxItem;
use store::{Pairing, Store, now_ms};

/// Sync every this often while the app runs, and right after each new operation.
const SYNC_INTERVAL: Duration = Duration::from_secs(10);
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(3);
/// Clock differences above this get a warning: offline operations are stamped with the device clock.
const CLOCK_WARNING_MS: i64 = 5 * 60 * 1000;
const PUSH_BATCH: usize = 50;

pub struct Config {
    pub db_path: PathBuf,
    /// `pos` or `manager`.
    pub role: &'static str,
    pub app_version: String,
    pub api_version: u32,
    /// Look for the PC by mDNS when its last address does not answer.
    pub discovery: bool,
}

impl Config {
    pub fn new(db_path: PathBuf, role: &'static str, app_version: &str) -> Config {
        Config { db_path, role, app_version: app_version.to_string(), api_version: API_VERSION, discovery: true }
    }
}

/// Something that stops syncing until the user acts.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Problem {
    /// The PC no longer knows this device (revoked, or its data came from another PC): pair again.
    Unpaired,
    /// The PC runs a different API version; this app must be updated to match the PC's version.
    #[serde(rename_all = "camelCase")]
    UpdateRequired { app_version: String },
    /// The PC's data was replaced (backup import, demo clear) while operations were waiting: send them into the
    /// new data, or discard them (`resolve_epoch`).
    EpochChanged,
}

#[derive(Serialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub paired: bool,
    /// The PC answered during the last attempt.
    pub online: bool,
    pub pending: i64,
    pub rejected: i64,
    pub last_sync_at: Option<i64>,
    /// PC clock minus device clock, from the last `hello`.
    pub clock_skew_ms: Option<i64>,
    pub clock_warning: bool,
    pub problem: Option<Problem>,
    pub host: Option<String>,
}

pub struct Client {
    store: Mutex<Store>,
    http: net::Http,
    role: &'static str,
    discovery: bool,
    status: Mutex<Status>,
    wake: (Mutex<bool>, Condvar),
    /// One sync cycle at a time (background loop and `sync_now` from a command).
    cycle: Mutex<()>,
}

/// A fresh uuid for an operation or for a shift / sale created on the device.
pub fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Reads the pairing QR code shown by the PC.
pub fn parse_qr(text: &str) -> Result<PairingQr> {
    let qr: PairingQr =
        serde_json::from_str(text).map_err(|_| ClientError::Invalid("هذا ليس رمز ربط من سنبلة".into()))?;
    if qr.v != 1 {
        return Err(ClientError::Invalid("رمز الربط من إصدار مختلف، حدّث التطبيق".into()));
    }
    Ok(qr)
}

impl Client {
    pub fn open(config: Config) -> Result<Client> {
        let store = Store::open(&config.db_path)?;
        let client = Client {
            store: Mutex::new(store),
            http: net::Http::new(config.api_version, config.app_version),
            role: config.role,
            discovery: config.discovery,
            status: Mutex::new(Status::default()),
            wake: (Mutex::new(false), Condvar::new()),
            cycle: Mutex::new(()),
        };
        client.refresh_counts()?;
        Ok(client)
    }

    fn snapshot_path(&self) -> &'static str {
        if self.role == ROLE_POS { "/api/pos/snapshot" } else { "/api/manager/snapshot" }
    }

    fn refresh_counts(&self) -> Result<()> {
        let store = self.store.lock().unwrap();
        let outbox = store.outbox()?;
        let paired = store.pairing()?;
        let mut s = self.status.lock().unwrap();
        s.paired = paired.is_some();
        s.host = paired.map(|p| p.host);
        s.pending = outbox.iter().filter(|i| i.status == "pending").count() as i64;
        s.rejected = outbox.iter().filter(|i| i.status == "rejected").count() as i64;
        Ok(())
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Wakes the background loop for an immediate sync.
    pub fn wake(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }

    /// Runs the sync loop on a background thread for the app's lifetime.
    pub fn start(self: &Arc<Self>) -> std::thread::JoinHandle<()> {
        let client = self.clone();
        std::thread::spawn(move || loop {
            client.sync_now();
            let (lock, cvar) = &client.wake;
            let woken = lock.lock().unwrap();
            let (mut woken, _) = cvar.wait_timeout_while(woken, SYNC_INTERVAL, |w| !*w).unwrap();
            *woken = false;
        })
    }

    // ---------- pairing ----------

    /// Pairs with the PC at the first of `hosts` that answers. `expected_server_id` comes from the QR code.
    pub fn pair(
        &self,
        hosts: &[String],
        port: u16,
        code: &str,
        expected_server_id: Option<&str>,
        device_name: &str,
    ) -> Result<()> {
        let previous = self.store.lock().unwrap().pairing()?;
        let body = json!({ "code": code.trim(), "deviceName": device_name, "role": self.role });
        let mut last_err = ClientError::Invalid("أدخل عنوان الحاسوب".into());
        for host in hosts.iter().map(|h| h.trim()).filter(|h| !h.is_empty()) {
            match self.http.call(host, port, Method::Post, "/api/pair", None, Some(&body)) {
                Ok(v) => {
                    let res: PairResponse = serde_json::from_value(v)?;
                    if expected_server_id.is_some_and(|id| id != res.server_id) {
                        return Err(ClientError::Invalid("رمز الربط لا يخص الحاسوب الذي أجاب على هذا العنوان".into()));
                    }
                    let store = self.store.lock().unwrap();
                    let other_pc = previous.as_ref().is_some_and(|p| p.server_id != res.server_id);
                    if other_pc && store.pending_count()? > 0 {
                        return Err(ClientError::Invalid(
                            "توجد عمليات لم تُرسل إلى الحاسوب السابق، أرسلها أو احذفها قبل الربط بحاسوب آخر".into(),
                        ));
                    }
                    if other_pc {
                        store.clear_pairing(false)?;
                    }
                    store.set_pairing(&Pairing {
                        server_id: res.server_id,
                        token: res.token,
                        host: host.to_string(),
                        port,
                        device_id: res.device_id,
                    })?;
                    drop(store);
                    self.status.lock().unwrap().problem = None;
                    self.refresh_counts()?;
                    self.wake();
                    return Ok(());
                }
                Err(e) if e.is_network() => last_err = e,
                Err(e) => return Err(e),
            }
        }
        Err(last_err)
    }

    /// Forgets the PC. Refuses while operations are waiting unless `discard_outbox`.
    pub fn unpair(&self, discard_outbox: bool) -> Result<()> {
        let store = self.store.lock().unwrap();
        let pending = store.pending_count()?;
        if pending > 0 && !discard_outbox {
            return Err(ClientError::Invalid(format!("توجد {pending} عمليات لم تُرسل إلى الحاسوب بعد")));
        }
        store.clear_pairing(discard_outbox)?;
        drop(store);
        *self.status.lock().unwrap() = Status::default();
        self.refresh_counts()
    }

    // ---------- outbox and cache ----------

    /// Queues an operation (`kind` and `data` as in `sonbola_core::protocol::OpBody`) and wakes the sync loop.
    /// Returns the operation's uuid.
    pub fn enqueue(&self, kind: &str, data: Value) -> Result<String> {
        let uuid = new_uuid();
        {
            let store = self.store.lock().unwrap();
            if store.pairing()?.is_none() {
                return Err(ClientError::Invalid("اربط الجهاز بالحاسوب أولاً".into()));
            }
            store.push(&uuid, kind, &data)?;
        }
        self.refresh_counts()?;
        self.wake();
        Ok(uuid)
    }

    pub fn outbox(&self) -> Result<Vec<OutboxItem>> {
        self.store.lock().unwrap().outbox()
    }

    /// Removes an operation from the outbox (typically a rejected one after the user fixed or dropped it).
    pub fn discard(&self, seq: i64) -> Result<()> {
        if !self.store.lock().unwrap().discard(seq)? {
            return Err(ClientError::Invalid("العملية غير موجودة".into()));
        }
        self.refresh_counts()
    }

    /// The last snapshot pulled from the PC and when (device ms); `None` before the first sync.
    pub fn snapshot(&self) -> Result<Option<(Value, i64)>> {
        self.store.lock().unwrap().cache("snapshot")
    }

    /// The snapshot plus the operations not yet reflected in it, read together so a device's local view (e.g. the
    /// POS shift and stock) never counts an operation twice or misses it while a sync is in flight.
    pub fn local_state(&self) -> Result<(Option<(Value, i64)>, Vec<OutboxItem>)> {
        let store = self.store.lock().unwrap();
        Ok((store.cache("snapshot")?, store.unreflected()?))
    }

    /// Answers `Problem::EpochChanged`: send the waiting operations into the PC's new data, or discard them.
    pub fn resolve_epoch(&self, send: bool) -> Result<()> {
        {
            let store = self.store.lock().unwrap();
            let Some(epoch) = store.meta("pending_epoch")?.filter(|e| !e.is_empty()) else {
                return Ok(());
            };
            if !send {
                store.discard_pending()?;
            }
            store.set_meta("db_epoch", &epoch)?;
            store.set_meta("pending_epoch", "")?;
        }
        self.status.lock().unwrap().problem = None;
        self.refresh_counts()?;
        self.wake();
        Ok(())
    }

    // ---------- talking to the PC ----------

    /// A direct request that needs the PC now (production preview, editing a daily sale).
    pub fn request(&self, method: Method, path: &str, body: Option<&Value>) -> Result<Value> {
        let pairing = self
            .store
            .lock()
            .unwrap()
            .pairing()?
            .ok_or_else(|| ClientError::Invalid("اربط الجهاز بالحاسوب أولاً".into()))?;
        let res = self.http.call(&pairing.host, pairing.port, method, path, Some(&pairing.token), body);
        if res.as_ref().is_err_and(|e| e.is_network()) {
            self.status.lock().unwrap().online = false;
        }
        res
    }

    fn hello_at(&self, p: &Pairing, host: &str) -> Result<Hello> {
        let hello: Hello =
            serde_json::from_value(self.http.call(host, p.port, Method::Get, "/api/hello", Some(&p.token), None)?)?;
        if hello.server_id != p.server_id {
            return Err(ClientError::Network("جهاز آخر يجيب على عنوان الحاسوب".into()));
        }
        Ok(hello)
    }

    /// `hello` at the last known address, else at the address mDNS finds (which is then remembered).
    fn hello(&self, p: &mut Pairing) -> Result<Hello> {
        match self.hello_at(p, &p.host) {
            Err(e) if e.is_network() && self.discovery => {
                let Some(host) = net::discover(&p.server_id, DISCOVERY_TIMEOUT).filter(|h| *h != p.host) else {
                    return Err(e);
                };
                let hello = self.hello_at(p, &host)?;
                self.store.lock().unwrap().set_host(&host)?;
                p.host = host;
                Ok(hello)
            }
            other => other,
        }
    }

    /// One sync cycle; never fails, the outcome is in the returned status.
    pub fn sync_now(&self) -> Status {
        let _cycle = self.cycle.lock().unwrap();
        let outcome = self.cycle_inner();
        {
            let mut s = self.status.lock().unwrap();
            match outcome {
                Ok(()) => {}
                Err(ClientError::Api { status: 401, .. }) => {
                    s.online = true;
                    s.problem = Some(Problem::Unpaired);
                }
                Err(ClientError::Api { status: 426, app_version, .. }) => {
                    s.online = true;
                    s.problem = Some(Problem::UpdateRequired { app_version: app_version.unwrap_or_default() });
                }
                Err(_) => s.online = false,
            }
        }
        let _ = self.refresh_counts();
        self.status()
    }

    fn cycle_inner(&self) -> Result<()> {
        let Some(mut p) = self.store.lock().unwrap().pairing()? else {
            return Ok(());
        };
        let hello = self.hello(&mut p)?;
        let skew = hello.server_time - now_ms();
        {
            let mut s = self.status.lock().unwrap();
            s.online = true;
            s.clock_skew_ms = Some(skew);
            s.clock_warning = skew.abs() > CLOCK_WARNING_MS;
        }

        let hold = {
            let store = self.store.lock().unwrap();
            match store.meta("db_epoch")? {
                None => store.set_meta("db_epoch", &hello.db_epoch)?,
                Some(known) if known != hello.db_epoch => {
                    store.clear_cache()?;
                    if store.pending_count()? > 0 {
                        store.set_meta("pending_epoch", &hello.db_epoch)?;
                    } else {
                        store.set_meta("db_epoch", &hello.db_epoch)?;
                    }
                }
                Some(_) => store.set_meta("pending_epoch", "")?,
            }
            store.meta("pending_epoch")?.is_some_and(|e| !e.is_empty())
        };
        self.status.lock().unwrap().problem = hold.then_some(Problem::EpochChanged);

        if !hold {
            self.push(&p)?;
        }
        let snapshot = self.http.call(&p.host, p.port, Method::Get, self.snapshot_path(), Some(&p.token), None)?;
        self.store.lock().unwrap().set_snapshot(&snapshot)?;
        self.status.lock().unwrap().last_sync_at = Some(now_ms());
        Ok(())
    }

    /// Sends pending operations oldest first. Stops at the first failure so order is kept; the PC skips any it
    /// already applied when they are resent.
    fn push(&self, p: &Pairing) -> Result<()> {
        let pending = self.store.lock().unwrap().pending()?;
        for batch in pending.chunks(PUSH_BATCH) {
            let ops: Vec<Value> =
                batch.iter().map(|i| json!({ "uuid": i.uuid, "kind": i.kind, "data": i.data })).collect();
            let res: OpsResponse = serde_json::from_value(self.http.call(
                &p.host,
                p.port,
                Method::Post,
                "/api/ops",
                Some(&p.token),
                Some(&json!({ "ops": ops })),
            )?)?;
            let store = self.store.lock().unwrap();
            for r in res.results {
                if r.status == "applied" {
                    store.mark_sent(&r.uuid)?;
                } else {
                    store.mark_rejected(&r.uuid, r.error.as_deref().unwrap_or("رفضها الحاسوب"))?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
