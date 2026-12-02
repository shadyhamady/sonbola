//! LAN API for the Android devices (POS tablet, manager phone), served on `0.0.0.0:PORT` while the app runs.
//! Wire types and rules live in `sonbola_core::protocol` and `services::{devices, sync}`; this file is the HTTP
//! glue: version check, token auth, role check, JSON errors, and the mDNS advertisement.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rusqlite::Connection;
use serde::Serialize;
use sonbola_core::error::AppError;
use sonbola_core::models::*;
use sonbola_core::protocol::*;
use sonbola_core::services::{devices, production, sales, sync};

pub struct Shared {
    pub db: Arc<Mutex<Connection>>,
    pub app_version: String,
    /// Called after devices changed data, so the PC's screens refresh.
    pub on_change: Box<dyn Fn() + Send + Sync>,
}

pub struct ApiErr(StatusCode, ApiError);

impl ApiErr {
    fn new(status: StatusCode, msg: &str) -> Self {
        ApiErr(status, ApiError { error: msg.to_string(), app_version: None })
    }
}

impl From<AppError> for ApiErr {
    fn from(e: AppError) -> Self {
        let status = match e {
            AppError::Validation(_) | AppError::NotFound => StatusCode::UNPROCESSABLE_ENTITY,
            AppError::Db(_) | AppError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        ApiErr::new(status, &e.to_string())
    }
}

impl IntoResponse for ApiErr {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiErr>;

fn check_api(shared: &Shared, headers: &HeaderMap) -> Result<(), ApiErr> {
    let client: Option<u32> = headers.get(HEADER_API).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    if client == Some(API_VERSION) {
        return Ok(());
    }
    Err(ApiErr(
        StatusCode::UPGRADE_REQUIRED,
        ApiError {
            error: format!("حدّث التطبيق إلى إصدار الحاسوب ({})", shared.app_version),
            app_version: Some(shared.app_version.clone()),
        },
    ))
}

/// Runs `f` on the database for an authenticated device with `role` (any role when `None`).
async fn with_device<T: Serialize + Send + 'static>(
    shared: Arc<Shared>,
    headers: HeaderMap,
    role: Option<&'static str>,
    f: impl FnOnce(&mut Connection, Device) -> Result<T, AppError> + Send + 'static,
) -> ApiResult<T> {
    check_api(&shared, &headers)?;
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::to_string);
    let version = headers.get(HEADER_APP_VERSION).and_then(|v| v.to_str().ok()).map(str::to_string);
    tokio::task::spawn_blocking(move || {
        let mut conn = shared.db.lock().unwrap();
        let unpaired = || ApiErr::new(StatusCode::UNAUTHORIZED, "أعد ربط الجهاز");
        let token = token.ok_or_else(unpaired)?;
        let device = devices::authenticate(&conn, &token, version.as_deref())?.ok_or_else(unpaired)?;
        if role.is_some_and(|r| r != device.role) {
            return Err(ApiErr::new(StatusCode::FORBIDDEN, "هذه العملية غير مسموحة لهذا الجهاز"));
        }
        Ok(Json(f(&mut conn, device)?))
    })
    .await
    .map_err(|e| ApiErr::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
}

async fn pair(State(s): State<Arc<Shared>>, headers: HeaderMap, Json(req): Json<PairRequest>) -> ApiResult<PairResponse> {
    check_api(&s, &headers)?;
    let shared = s.clone();
    let res = tokio::task::spawn_blocking(move || devices::pair(&mut shared.db.lock().unwrap(), &req))
        .await
        .map_err(|e| ApiErr::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))??;
    (s.on_change)();
    Ok(Json(res))
}

async fn hello(State(s): State<Arc<Shared>>, headers: HeaderMap) -> ApiResult<Hello> {
    let version = s.app_version.clone();
    with_device(s, headers, None, move |c, _| sync::hello(c, &version)).await
}

async fn pos_snapshot(State(s): State<Arc<Shared>>, headers: HeaderMap) -> ApiResult<PosSnapshot> {
    with_device(s, headers, Some(ROLE_POS), |c, _| sync::pos_snapshot(c)).await
}

async fn manager_snapshot(State(s): State<Arc<Shared>>, headers: HeaderMap) -> ApiResult<ManagerSnapshot> {
    with_device(s, headers, Some(ROLE_MANAGER), |c, _| sync::manager_snapshot(c)).await
}

async fn ops(State(s): State<Arc<Shared>>, headers: HeaderMap, Json(req): Json<OpsRequest>) -> ApiResult<OpsResponse> {
    let res = with_device(s.clone(), headers, None, move |c, d| sync::apply_ops(c, &d, req.ops)).await?;
    if !res.0.is_empty() {
        (s.on_change)();
    }
    Ok(Json(OpsResponse { results: res.0 }))
}

async fn production_preview(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    Json(input): Json<ProductionInput>,
) -> ApiResult<ProductionPreview> {
    with_device(s, headers, Some(ROLE_MANAGER), move |c, _| production::preview_production(c, input)).await
}

async fn update_daily_sale(
    State(s): State<Arc<Shared>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<DailySaleInput>,
) -> ApiResult<()> {
    let res = with_device(s.clone(), headers, Some(ROLE_MANAGER), move |c, _| {
        sales::update_daily_sale(c, DailySaleInput { id: Some(id), ..input })
    })
    .await?;
    (s.on_change)();
    Ok(res)
}

async fn delete_daily_sale(State(s): State<Arc<Shared>>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<()> {
    let res = with_device(s.clone(), headers, Some(ROLE_MANAGER), move |c, _| sales::delete_daily_sale(c, id)).await?;
    (s.on_change)();
    Ok(res)
}

pub fn router(shared: Arc<Shared>) -> Router {
    Router::new()
        .route("/api/pair", post(pair))
        .route("/api/hello", get(hello))
        .route("/api/pos/snapshot", get(pos_snapshot))
        .route("/api/manager/snapshot", get(manager_snapshot))
        .route("/api/ops", post(ops))
        .route("/api/manager/production-preview", post(production_preview))
        .route("/api/manager/daily-sales/{id}", put(update_daily_sale).delete(delete_daily_sale))
        .with_state(shared)
}

pub async fn serve(shared: Arc<Shared>) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", PORT)).await?;
    axum::serve(listener, router(shared)).await
}

/// This PC's IPv4 addresses on the local network, for the pairing QR code.
pub fn lan_hosts() -> Vec<String> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip.to_string()),
            _ => None,
        })
        .collect()
}

/// Advertises the API over mDNS so devices find the PC again when its address changes. The returned daemon
/// must be kept alive for the advertisement to stay up.
pub fn advertise(server_id: &str, app_version: &str) -> Result<mdns_sd::ServiceDaemon, mdns_sd::Error> {
    let daemon = mdns_sd::ServiceDaemon::new()?;
    let props = [("serverId", server_id), ("api", &API_VERSION.to_string()), ("version", app_version)];
    let info = mdns_sd::ServiceInfo::new(
        MDNS_SERVICE,
        &format!("sonbola-{server_id}"),
        &format!("sonbola-{server_id}.local."),
        "",
        PORT,
        &props[..],
    )?
    .enable_addr_auto();
    daemon.register(info)?;
    Ok(daemon)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tower::ServiceExt;

    struct Client {
        app: Router,
        token: Option<String>,
        api: u32,
    }

    impl Client {
        async fn call(&self, method: &str, path: &str, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
            let mut req = Request::builder().method(method).uri(path).header(HEADER_API, self.api.to_string());
            if let Some(t) = &self.token {
                req = req.header("authorization", format!("Bearer {t}"));
            }
            let req = match body {
                Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())),
                None => req.body(Body::empty()),
            }
            .unwrap();
            let res = self.app.clone().oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
        }
    }

    #[tokio::test]
    async fn pair_sync_and_auth_errors_over_http() {
        let db = Arc::new(Mutex::new(sonbola_core::db::open_in_memory().unwrap()));
        let changes = Arc::new(AtomicUsize::new(0));
        let counter = changes.clone();
        let shared = Arc::new(Shared {
            db: db.clone(),
            app_version: "9.9.9".into(),
            on_change: Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        });
        let mut client = Client { app: router(shared), token: None, api: API_VERSION };

        let code = devices::start_pairing(&db.lock().unwrap()).unwrap().0;
        let (status, body) = client
            .call("POST", "/api/pair", Some(serde_json::json!({ "code": code, "deviceName": "تابلت", "role": "pos" })))
            .await;
        assert_eq!(status, StatusCode::OK);
        client.token = Some(body["token"].as_str().unwrap().to_string());

        let (status, hello) = client.call("GET", "/api/hello", None).await;
        assert_eq!((status, hello["appVersion"].as_str()), (StatusCode::OK, Some("9.9.9")));

        let open = serde_json::json!({ "ops": [{ "uuid": "o1", "kind": "open_shift",
            "data": { "uuid": "s1", "openedAt": 1, "openingCashMilli": 0 } }] });
        let (status, res) = client.call("POST", "/api/ops", Some(open)).await;
        assert_eq!((status, res["results"][0]["status"].as_str()), (StatusCode::OK, Some("applied")));
        let (_, snap) = client.call("GET", "/api/pos/snapshot", None).await;
        assert_eq!(snap["openShift"]["shift"]["uuid"], "s1");
        assert_eq!(changes.load(Ordering::SeqCst), 2); // pairing + ops

        // Wrong role, then an older app, then a revoked device.
        let (status, _) = client.call("GET", "/api/manager/snapshot", None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        client.api = API_VERSION + 1;
        let (status, err) = client.call("GET", "/api/hello", None).await;
        assert_eq!((status, err["appVersion"].as_str()), (StatusCode::UPGRADE_REQUIRED, Some("9.9.9")));
        client.api = API_VERSION;
        let id = devices::list_devices(&db.lock().unwrap()).unwrap()[0].id;
        devices::revoke_device(&db.lock().unwrap(), id).unwrap();
        let (status, err) = client.call("GET", "/api/hello", None).await;
        assert_eq!((status, err["error"].as_str()), (StatusCode::UNAUTHORIZED, Some("أعد ربط الجهاز")));

        let (status, err) = client
            .call("POST", "/api/pair", Some(serde_json::json!({ "code": "x", "deviceName": "a", "role": "pos" })))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(err["error"].as_str().unwrap().contains("رمز الربط"));
    }
}
