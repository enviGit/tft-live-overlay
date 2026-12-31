//! TFT Live Overlay: follows a running match by itself. Reads the files that the
//! TFT client writes and small parts of its window, never the game's memory.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod advice;
mod augments;
mod bench;
mod client;
mod coach;
mod guide;
mod live;
mod marks;
mod names;
mod ocr;
mod odds;
mod planner;
mod rivals;
mod screen;
mod settings;
mod web;
mod window;

fn main() {
    if let Err(problem) = window::run() {
        window::complain(&problem.message());
    }
}
