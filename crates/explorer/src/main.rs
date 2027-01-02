#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! A file explorer made of glass islands. It shows, finds and opens files, and has Windows copy, move,
//! rename and delete them.
mod app;
mod code;
mod disk;
mod drag;
mod hunt;
mod look;
mod md;
mod model;
mod note;
mod ops;
mod pack;
mod page;
mod shelf;
mod system;
mod vault;
mod view;
mod win;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = system::command(&args).unwrap_or_else(|| win::run(system::wish(&args)));
    if let Err(e) = done {
        win::failed(&e);
        std::process::exit(1);
    }
}
