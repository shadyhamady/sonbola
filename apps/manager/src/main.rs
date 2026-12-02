// Desktop entry for development only; the shipped app is the Android build (`pnpm manager android build`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    sonbola_manager_lib::run()
}
