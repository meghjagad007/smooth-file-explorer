#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! A file explorer made of glass islands. It shows, finds and opens files, and has Windows copy, move,
//! rename and delete them.
mod app;
mod disk;
mod drag;
mod model;
mod ops;
mod view;
mod win;

fn main() {
    let at = std::env::args().nth(1);
    if let Err(e) = win::run(at) {
        win::failed(&e);
        std::process::exit(1);
    }
}
