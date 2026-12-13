#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod chart;
mod details;
mod hardware;
mod icons;
mod integration;
mod material;
mod model;
mod paint;
mod sensors;
mod thermal;
mod ui;

fn main() {
    if std::env::args().any(|arg| arg == "--probe") {
        let mut sensors = sensors::Sensors::default();
        for i in 0..4 {
            let sample = sensors.sample(&mut details::Details::default());
            println!("{sample:?}");
            if i < 3 {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        return;
    }
    let Some(_graphics) = chart::GraphicsSession::start() else {
        return;
    };
    ui::run();
}
