//! TFT Live Overlay: follows a running match by itself. Reads the files that the
//! TFT client writes and small parts of its window, never the game's memory.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod client;
mod live;
mod names;
mod ocr;
mod screen;
mod window;

fn main() {
    if let Err(problem) = window::run() {
        window::complain(&problem.message());
    }
}
