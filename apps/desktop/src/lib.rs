pub mod commands;
pub mod server;
mod tray;

use std::sync::{Arc, Mutex};

use sonbola_core::db;
use sonbola_core::services::devices;
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

pub struct AppState(pub Arc<Mutex<rusqlite::Connection>>);

/// Start with the OS by default, once: after that the user's choice in Settings wins. Debug builds never
/// register, so a development binary does not end up in the login items.
fn apply_default_autostart(app: &tauri::App, conn: &rusqlite::Connection) -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Ok(());
    }
    let done = conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('autostart_defaulted', '1')", [])?;
    if done == 1 {
        app.autolaunch().enable()?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be first: a second launch focuses the running app instead of starting another server.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![tray::HIDDEN_ARG])))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(tray::on_window_event)
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let db = Arc::new(Mutex::new(db::open(&dir.join("sonbola.db"))?));
            let app_version = app.package_info().version.to_string();
            let server_id = devices::server_id(&db.lock().unwrap())?;

            let handle = app.handle().clone();
            let shared = Arc::new(server::Shared {
                db: db.clone(),
                app_version: app_version.clone(),
                on_change: Box::new(move || {
                    let _ = handle.emit("data-changed", ());
                }),
            });
            // A failure here (port taken, no network) must not stop the management app itself.
            tauri::async_runtime::spawn(async move {
                if let Err(e) = server::serve(shared).await {
                    eprintln!("LAN server stopped: {e}");
                }
            });
            let mdns = server::advertise(&server_id, &app_version)
                .inspect_err(|e| eprintln!("mDNS advertisement failed: {e}"))
                .ok();
            // Managed only to keep the advertisement alive for the app's lifetime.
            app.manage(mdns);
            if let Err(e) = apply_default_autostart(app, &db.lock().unwrap()) {
                eprintln!("autostart setup failed: {e}");
            }
            app.manage(AppState(db));
            tray::build(app)?;
            // The window starts hidden (tauri.conf.json); a login start stays in the tray.
            if !std::env::args().any(|a| a == tray::HIDDEN_ARG) {
                tray::show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::list_ingredients,
            commands::create_ingredient,
            commands::update_ingredient,
            commands::set_ingredient_archived,
            commands::list_product_categories,
            commands::create_product_category,
            commands::rename_product_category,
            commands::delete_product_category,
            commands::list_products,
            commands::get_recipe,
            commands::save_product,
            commands::set_product_archived,
            commands::list_suppliers,
            commands::create_supplier,
            commands::update_supplier,
            commands::set_supplier_archived,
            commands::create_purchase,
            commands::list_purchases,
            commands::add_purchase_payment,
            commands::delete_purchase_payment,
            commands::delete_purchase,
            commands::create_stock_adjustment,
            commands::list_stock_adjustments,
            commands::delete_stock_adjustment,
            commands::preview_production,
            commands::record_production,
            commands::list_productions,
            commands::list_staff,
            commands::create_staff,
            commands::update_staff,
            commands::set_staff_archived,
            commands::list_staff_rates,
            commands::set_staff_rate,
            commands::create_payroll_payment,
            commands::delete_payroll_payment,
            commands::list_payroll_payments,
            commands::staff_statement,
            commands::list_expense_categories,
            commands::create_expense_category,
            commands::rename_expense_category,
            commands::delete_expense_category,
            commands::list_expenses,
            commands::create_expense,
            commands::update_expense,
            commands::delete_expense,
            commands::create_diesel_log,
            commands::list_diesel_logs,
            commands::delete_diesel_log,
            commands::get_open_shift,
            commands::shift_summary,
            commands::list_shifts,
            commands::list_sales,
            commands::create_daily_sale,
            commands::update_daily_sale,
            commands::delete_daily_sale,
            commands::list_daily_sales,
            commands::period_report,
            commands::monthly_summary,
            commands::dashboard_snapshot,
            commands::load_demo_data,
            commands::clear_demo_data,
            commands::export_backup,
            commands::import_backup,
            commands::set_pin,
            commands::verify_pin,
            commands::remove_pin,
            commands::reset_pin,
            commands::start_pairing,
            commands::list_devices,
            commands::revoke_device
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
