#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[macro_use]
mod i18n;
mod chart;
mod details;
mod hardware;
mod icons;
mod integration;
mod material;
mod model;
mod paint;
mod sensors;
#[cfg(not(feature = "store"))]
mod thermal;
mod ui;

const APP_TITLE: *const u16 = if cfg!(feature = "store") {
    windows_sys::core::w!("Pulse Metrics")
} else {
    windows_sys::core::w!("Pulse Rust")
};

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
    // This UI only displays readings and menus. Avoid loading an input method
    // on focus. Do this before GDI+ or the bar can create a top-level window.
    // Revisit if an editable control is added to this thread.
    unsafe {
        windows_sys::Win32::UI::Input::Ime::ImmDisableIME(
            windows_sys::Win32::System::Threading::GetCurrentThreadId(),
        );
    }
    let Some(_graphics) = chart::GraphicsSession::start() else {
        return;
    };
    ui::run();
}
