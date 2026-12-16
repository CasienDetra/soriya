#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod gesture;
mod input;
mod platform;
mod preferences;
mod update;

fn main() {
    app::run();
}
