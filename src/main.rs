//! TFT Live Overlay: follows a running match by itself. Reads the files that the
//! TFT client writes and small parts of its window, never the game's memory.
#![cfg_attr(not(test), windows_subsystem = "windows")]
// The trace for the tests is one long list.
#![recursion_limit = "256"]

mod advice;
mod anvils;
mod augments;
mod bench;
mod board;
mod bunny;
mod choosing;
mod client;
mod coach;
mod digits;
mod duo;
mod encounters;
mod glance;
mod guide;
mod hotkeys;
mod items;
mod lang;
mod lens;
mod live;
mod marks;
mod motion;
mod names;
mod ocr;
mod odds;
mod pages;
mod paint;
mod panel;
mod planner;
mod rivals;
mod screen;
mod settings;
mod sight;
mod spare;
mod stands;
mod stats;
mod ui;
mod update;
mod web;
mod window;

fn main() {
    if let Err(problem) = window::run() {
        window::complain(&problem.message());
    }
    update::restart();
    window::end();
}
