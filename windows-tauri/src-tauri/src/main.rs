// Release builds are GUI apps: without this Windows opens a black console window next to the player.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    k4_audio_lib::run()
}
