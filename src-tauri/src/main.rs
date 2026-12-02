// Sin consola negra detrás del programa en Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    atlas_isla_lib::run()
}
