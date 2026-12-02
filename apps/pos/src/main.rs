// Desktop entry for development only; the shipped app is the Android build (`pnpm pos:android build`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    sonbola_pos_lib::run()
}
