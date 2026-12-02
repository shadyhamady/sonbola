//! Bakery domain: SQLite schema, migrations and business services. No Tauri dependency, so the desktop app
//! and its LAN server share it.

pub mod db;
pub mod error;
pub mod models;
pub mod protocol;
pub mod services;
