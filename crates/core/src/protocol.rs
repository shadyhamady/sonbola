//! Wire types of the LAN API between the PC and the Android devices (JSON, camelCase).
//!
//! The PC serves it from `apps/desktop/src/server.rs`; devices call it from their Rust core. Any change to these
//! shapes or to the meaning of an endpoint bumps `API_VERSION`; a device with a different version stops syncing
//! and keeps its outbox until it is updated.

use serde::{Deserialize, Serialize};

use crate::models::*;

pub const API_VERSION: u32 = 1;
pub const PORT: u16 = 47123;
pub const MDNS_SERVICE: &str = "_sonbola._tcp.local.";
/// Request header carrying the client's `API_VERSION`.
pub const HEADER_API: &str = "x-sonbola-api";
/// Request header carrying the client's app version (shown on the PC's devices list).
pub const HEADER_APP_VERSION: &str = "x-sonbola-version";

pub const ROLE_POS: &str = "pos";
pub const ROLE_MANAGER: &str = "manager";

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    pub code: String,
    pub device_name: String,
    pub role: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PairResponse {
    pub device_id: i64,
    pub token: String,
    pub server_id: String,
}

/// What the PC shows while a device is being paired; `qr` is the QR code's text.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub code: String,
    pub expires_at: i64,
    pub server_id: String,
    pub hosts: Vec<String>,
    pub port: u16,
    pub qr: String,
}

/// The QR code payload: `{"v":1,"serverId":…,"hosts":[…],"port":…,"code":…}`.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PairingQr {
    pub v: u32,
    pub server_id: String,
    pub hosts: Vec<String>,
    pub port: u16,
    pub code: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub server_id: String,
    pub api_version: u32,
    pub app_version: String,
    pub db_epoch: String,
    pub server_time: i64,
}

/// One queued operation. `uuid` is generated on the device and makes the operation idempotent.
#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Op {
    pub uuid: String,
    #[serde(flatten)]
    pub body: OpBody,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum OpBody {
    // POS tablet
    OpenShift(DeviceOpenShiftInput),
    Sale(DeviceSaleInput),
    VoidSale(DeviceVoidSaleInput),
    CloseShift(DeviceCloseShiftInput),
    // Manager phone (new entries only; edits need a connection and use their own endpoints)
    Expense(NewExpense),
    Production(RecordProductionInput),
    DieselLog(DieselLogInput),
    DailySale(DailySaleInput),
}

impl OpBody {
    pub fn kind(&self) -> &'static str {
        match self {
            OpBody::OpenShift(_) => "open_shift",
            OpBody::Sale(_) => "sale",
            OpBody::VoidSale(_) => "void_sale",
            OpBody::CloseShift(_) => "close_shift",
            OpBody::Expense(_) => "expense",
            OpBody::Production(_) => "production",
            OpBody::DieselLog(_) => "diesel_log",
            OpBody::DailySale(_) => "daily_sale",
        }
    }

    pub fn role(&self) -> &'static str {
        match self {
            OpBody::OpenShift(_) | OpBody::Sale(_) | OpBody::VoidSale(_) | OpBody::CloseShift(_) => ROLE_POS,
            _ => ROLE_MANAGER,
        }
    }
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OpsRequest {
    pub ops: Vec<Op>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    pub uuid: String,
    /// `applied` or `rejected`.
    pub status: String,
    /// Arabic message for a rejected operation.
    pub error: Option<String>,
    /// Id of the created row (sale, shift, expense, …) when applied.
    pub result_id: Option<i64>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OpsResponse {
    pub results: Vec<OpResult>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PosSnapshot {
    pub db_epoch: String,
    pub settings: Settings,
    pub categories: Vec<Category>,
    /// Products that can be sold: not archived and priced.
    pub products: Vec<Product>,
    pub open_shift: Option<ShiftSummary>,
    /// Sales of the open shift (voided ones included), so the tablet can show and void them.
    pub shift_sales: Vec<Sale>,
}

/// The management PIN as stored on the PC, so the phone can check it offline. Absent when no PIN is set.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PinHash {
    pub salt: String,
    pub hash: String,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ManagerSnapshot {
    pub db_epoch: String,
    pub server_time: i64,
    pub settings: Settings,
    /// The PC's local day.
    pub today: PeriodReport,
    pub open_shift: Option<ShiftSummary>,
    /// Most recent `last_seen_at` among active POS devices.
    pub pos_last_seen_at: Option<i64>,
    pub dashboard: Snapshot,
    pub products: Vec<Product>,
    pub production_staff: Vec<Staff>,
    pub expense_categories: Vec<Category>,
    pub ingredients: Vec<Ingredient>,
    /// Manual daily sales of the last 30 days, newest first.
    pub daily_sales: Vec<DailySale>,
    pub pin: Option<PinHash>,
    /// Weight-measured recipe lines per product, for the kg production entry (`basisIngredientId` choices).
    pub recipes: Vec<ProductRecipe>,
}

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProductRecipe {
    pub product_id: i64,
    pub lines: Vec<RecipeLine>,
}

/// Error body of every non-2xx response.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub error: String,
    /// Set on an API version mismatch (HTTP 426): the PC's app version to update to.
    pub app_version: Option<String>,
}
