//! Win32 dispatch. The window procedure only paints or queues actions. Modal menus and
//! window positioning run outside dispatch so synchronous Win32 callbacks are safe.
use crate::i18n::tr;
use crate::{
    details::{self, Details},
    i18n::Language,
    integration,
    model::*,
    paint::{self, View, px},
    sensors::Sensors,
};
use std::{
    cell::RefCell,
    collections::VecDeque,
    ptr::{null, null_mut},
    sync::mpsc,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Registry::*, Threading::CreateMutexW},
        UI::{Controls::MARGINS, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

const SAMPLE: u32 = WM_APP + 1;
const LEAVE: u32 = 0x02a3;
const CARD_WIDTH: i32 = 336;
fn card_height(m: Metric) -> i32 {
    match m {
        Metric::Cpu | Metric::Memory | Metric::Disk => 432,
        Metric::Network => 376,
        _ => 316,
    }
}
const SWITCH_TIMER: usize = 12;

struct State {
    gateway: details::gateway::Probe,
    addresses: bool,
    temperature_chart: bool,
    scroll: i32,
    panel_height: i32,
    details: Details,
    pinned: bool,
    settings: Settings,
    layout: Layout,
    history: History,
    selected: Option<Metric>,
    hover: Option<usize>,
    inspection: Inspection,
    drag: Option<[i32; 2]>,
    dpi: i32,
    dark: bool,
}
impl State {
    fn view(&self, detail: bool) -> View<'_> {
        View {
            addresses: self.addresses,
            gateway: if detail && self.selected == Some(Metric::Network) {
                self.gateway.snapshot()
            } else {
                Default::default()
            },
            temperature_chart: self.temperature_chart,
            #[cfg(not(feature = "store"))]
            thermal: crate::thermal::status(),
            scroll: self.scroll,
            details: &self.details,
            pinned: self.pinned,
            history: if detail {
                self.inspection.data(&self.history)
            } else {
                &self.history
            },
            settings: &self.settings,
            layout: &self.layout,
            selected: self.selected,
            hover: self.hover,
            scrub: self.inspection.x,
            dpi: self.dpi,
            dark: match self.settings.theme {
                Theme::System if detail && self.settings.style == Style::Classic => true,
                Theme::System => self.dark,
                Theme::Dark => true,
                Theme::Light => false,
            },
        }
    }
    fn logical(&self, x: i32) -> i32 {
        (x * 96 + self.dpi / 2) / self.dpi
    }
    fn scroll_by(&mut self, delta: i32) {
        let full = self
            .selected
            .and_then(|m| paint::content_height(self.settings.style, m, &self.details))
            .unwrap_or(0);
        self.scroll = (self.scroll + delta).clamp(0, (full - self.panel_height).max(0));
    }
    fn bar_hit(&self, x: i32, y: i32) -> Option<usize> {
        // Invert px() at cell boundaries, including fractional display scales.
        let to_cell = |p: i32| (p * 96 + 47).div_euclid(self.dpi);
        self.layout.hit(to_cell(x), to_cell(y))
    }
}
#[derive(Clone, Copy)]
struct Windows {
    bar: HWND,
    card: HWND,
}
#[derive(Clone, Copy)]
struct Event {
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
}
thread_local! {
    static STATE:RefCell<Option<State>>=const{RefCell::new(None)};
    static EVENTS:RefCell<VecDeque<Event>>=const{RefCell::new(VecDeque::new())};
}
fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(|slot| f(slot.as_mut().expect("initialized before dispatch")))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn theme() -> bool {
    let mut light = 1u32;
    let mut bytes = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut bytes,
        );
    }
    light == 0
}
fn layout(settings: &Settings, dpi: i32) -> Layout {
    let logical = |p: i32| (p * 96 + dpi / 2) / dpi;
    unsafe {
        let tray = FindWindowW(w!("Shell_TrayWnd"), null());
        let band = FindWindowExW(tray, null_mut(), w!("ReBarWindow32"), null());
        let (mut t, mut b) = (RECT::default(), RECT::default());
        let valid = !tray.is_null()
            && !band.is_null()
            && GetWindowRect(tray, &mut t) != 0
            && GetWindowRect(band, &mut b) != 0;
        let screen = logical(GetSystemMetrics(SM_CXSCREEN));
        let space = if valid {
            (logical(b.left) - 48).min(screen / 2)
        } else {
            0
        };
        Layout::new(
            settings,
            space,
            screen,
            logical(t.top),
            logical(t.bottom - t.top),
        )
    }
}
fn fullscreen() -> bool {
    unsafe {
        let hw = GetForegroundWindow();
        let mut r = RECT::default();
        if hw.is_null() || hw == GetShellWindow() || hw == FindWindowW(w!("Shell_TrayWnd"), null())
        {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(hw, class.as_mut_ptr(), 64);
        if String::from_utf16_lossy(&class[..n.max(0) as usize]) == "WorkerW" {
            return false;
        }
        GetWindowRect(hw, &mut r) != 0
            && r.left == 0
            && r.top == 0
            && r.right == GetSystemMetrics(SM_CXSCREEN)
            && r.bottom == GetSystemMetrics(SM_CYSCREEN)
    }
}
fn invalidate(hwnd: HWND) {
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
}
// Keep the system shadow and antialiased corners while drawing the entire client area.
fn panel_frame(card: HWND, dark: bool) {
    unsafe {
        let set = |attr: i32, value: i32| {
            DwmSetWindowAttribute(
                card,
                attr as u32,
                std::ptr::addr_of!(value).cast(),
                size_of::<i32>() as u32,
            )
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
        set(
            DWMWA_BORDER_COLOR,
            if dark { 0x003b3939 } else { 0x00d3ceca },
        );
        let margins = MARGINS {
            cxLeftWidth: 1,
            cxRightWidth: 1,
            cyTopHeight: 1,
            cyBottomHeight: 1,
        };
        DwmExtendFrameIntoClientArea(card, &margins);
    }
}
impl Windows {
    fn round(self, hwnd: HWND, w: i32, h: i32, d: i32) {
        // A successful SetWindowRgn transfers ownership to USER32.
        unsafe {
            let region = if d > 0 {
                CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d)
            } else {
                null_mut()
            };
            if SetWindowRgn(hwnd, region, 1) == 0 && !region.is_null() {
                DeleteObject(region);
            }
        }
    }
    fn start_drag(self, x: i32, y: i32) {
        self.close_card();
        state(|s| s.drag = Some([x, y]));
        unsafe {
            SetCapture(self.bar);
        }
    }
    fn move_drag(self) {
        let Some([dx, dy]) = state(|s| s.drag) else {
            return;
        };
        let mut p = POINT::default();
        unsafe {
            if GetCursorPos(&mut p) == 0 {
                return;
            }
            let (x, y) = state(|s| {
                let left = (p.x - dx).clamp(
                    0,
                    (GetSystemMetrics(SM_CXSCREEN) - px(s.layout.width, s.dpi)).max(0),
                );
                let top = (p.y - dy).clamp(
                    0,
                    (GetSystemMetrics(SM_CYSCREEN) - px(s.layout.height, s.dpi)).max(0),
                );
                s.settings.dock = Dock::Free;
                s.settings.position = Some([s.logical(left), s.logical(top)]);
                (left, top)
            });
            SetWindowPos(
                self.bar,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    fn end_drag(self) {
        if state(|s| s.drag.take()).is_none() {
            return;
        }
        unsafe {
            if GetCapture() == self.bar {
                ReleaseCapture();
            }
        }
        let prefs = state(|s| s.settings.clone());
        self.apply(prefs);
    }
    fn close_card(self) {
        details::select(None, false);
        paint::release_detail_fonts();
        state(|s| {
            if s.selected == Some(Metric::Network) {
                s.gateway = Default::default();
            }
            s.pinned = false;
            s.details = Details::default();
            s.addresses = false;
            s.selected = None;
            s.inspection = Inspection::default();
        });
        unsafe {
            KillTimer(self.bar, SWITCH_TIMER);
            ShowWindow(self.card, SW_HIDE);
        }
        invalidate(self.bar);
    }
    fn sync(self) {
        if state(|s| s.drag.is_some()) {
            return;
        }
        let dpi = unsafe { GetDpiForSystem() } as i32;
        let (next, frame) = state(|s| (layout(&s.settings, dpi), s.settings.frame));
        let height = px(next.height, dpi);
        let (x, y, w) = (px(next.x, dpi), px(next.y, dpi), px(next.width, dpi));
        let changed = state(|s| {
            let changed = s.layout != next || s.dpi != dpi;
            s.layout = next;
            s.dpi = dpi;
            changed
        });
        if changed {
            self.close_card();
            state(|s| s.hover = None);
        }
        if fullscreen() {
            if state(|s| s.selected.is_some()) {
                self.close_card();
            }
            unsafe {
                ShowWindow(self.bar, SW_HIDE);
            }
            return;
        }
        let first = unsafe { IsWindowVisible(self.bar) == 0 };
        unsafe {
            // Explorer can raise the taskbar after Win+D or a shell restart.
            // Reposition only if geometry changed or the shell actually covers us.
            let center = POINT {
                x: x + w / 2,
                y: y + height / 2,
            };
            let top = GetAncestor(WindowFromPoint(center), GA_ROOT);
            if changed
                || first
                || (!top.is_null()
                    && top != self.bar
                    && top == FindWindowW(w!("Shell_TrayWnd"), null()))
            {
                SetWindowPos(
                    self.bar,
                    HWND_TOPMOST,
                    x,
                    y,
                    w,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        if changed || first {
            self.round(
                self.bar,
                w,
                height,
                if frame {
                    px(2 * paint::FRAME_RADIUS, dpi)
                } else if state(|s| s.layout.floating) {
                    px(24, dpi)
                } else {
                    0
                },
            );
        }
        invalidate(self.bar);
        if state(|s| s.selected.is_some()) {
            invalidate(self.card);
        }
    }
    fn show_item(self, k: usize, toggle: bool) {
        unsafe {
            KillTimer(self.bar, SWITCH_TIMER);
        }
        let open = state(|s| {
            let m = *s.settings.order.get(k)?;
            if toggle && s.selected == Some(m) {
                return None;
            }
            if s.selected == Some(Metric::Network) && m != Metric::Network {
                s.gateway = Default::default();
            }
            s.addresses = false;
            s.selected = Some(m);
            let full_height = paint::classic_height(s.settings.style, m);
            details::select(Some(m), full_height.is_some());
            s.details = Details::default();
            s.inspection = Inspection::default();
            let cell = s.layout.cells[k];
            let center = s.layout.x + cell.x + cell.width / 2;
            let screen = s.logical(unsafe { GetSystemMetrics(SM_CYSCREEN) });
            let available = if s.layout.floating {
                screen - 18
            } else {
                s.layout.y - 23
            };
            let height =
                full_height.map_or_else(|| card_height(m), |full| full.min(available.max(200)));
            s.scroll = 0;
            s.panel_height = height;
            let y = if s.layout.y > height + 10 {
                s.layout.y - height - 9
            } else {
                s.layout.y + s.layout.height + 7
            };
            Some((center - CARD_WIDTH / 2, y, s.dpi, height))
        });
        let Some((x, y, dpi, height)) = open else {
            self.close_card();
            return;
        };
        unsafe {
            let width = px(CARD_WIDTH, dpi);
            let edge = px(10, dpi);
            let left = px(x, dpi).clamp(
                edge,
                (GetSystemMetrics(SM_CXSCREEN) - width - edge).max(edge),
            );
            let top = px(y, dpi).clamp(
                4,
                (GetSystemMetrics(SM_CYSCREEN) - px(height, dpi) - 4).max(4),
            );
            panel_frame(self.card, state(|s| s.view(true).dark));
            SetWindowPos(
                self.card,
                HWND_TOPMOST,
                left,
                top,
                width,
                px(height, dpi),
                SWP_FRAMECHANGED | SWP_SHOWWINDOW | if toggle { 0 } else { SWP_NOACTIVATE },
            );
            if toggle {
                SetForegroundWindow(self.card);
            }
        }
        invalidate(self.bar);
        invalidate(self.card);
    }
    #[cfg(not(feature = "store"))]
    fn monitoring(self) {
        let mut prefs = state(|s| s.settings.clone());
        let current = prefs.enhanced_monitoring.unwrap_or(false);
        let Some(active) = integration::choose_monitoring(self.bar, current) else {
            return;
        };
        prefs.enhanced_monitoring = Some(enable_sensors(self.bar, active));
        self.apply(prefs);
    }
    fn menu(self, x: i32, y: i32) {
        self.close_card();
        let (mut prefs, index) = state(|s| (s.settings.clone(), s.bar_hit(x, y)));
        let command = popup_menu(self.bar, &prefs, index);
        let style = match command {
            1..=3 => Some([Style::Mini, Style::Compact, Style::Graph][command - 1]),
            6 => Some(Style::Strip),
            15 => Some(Style::Stack),
            19 => Some(Style::Classic),
            _ => None,
        };
        if let Some(style) = style {
            prefs.choose_style(style, crate::sensors::has_battery());
            self.apply(prefs);
            return;
        }
        match command {
            4 => prefs.mono = !prefs.mono,
            5 => prefs.glide = !prefs.glide,
            16 => prefs.frame = !prefs.frame,
            17 => prefs.dividers = !prefs.dividers,
            18 => prefs.row_dividers = !prefs.row_dividers,
            32 => prefs.wallpaper_tint = !prefs.wallpaper_tint,
            7..=9 => prefs.theme = [Theme::System, Theme::Light, Theme::Dark][command - 7],
            14 => prefs.dock = Dock::Free,
            10..=13 => {
                prefs.dock = [Dock::Left, Dock::Center, Dock::Start, Dock::Top][command - 10]
            }
            20..=26 => {
                let metric = ALL[command - 20];
                prefs.toggle(metric);
            }
            30 | 31 => {
                if let Some(i) = index {
                    let j = if command == 30 {
                        i.saturating_sub(1)
                    } else {
                        (i + 1).min(prefs.order.len() - 1)
                    };
                    prefs.order.swap(i, j);
                }
            }
            33 => prefs.language = Language::English,
            34 => prefs.language = Language::Chinese,
            40 => {
                let keep_temp = prefs.order.contains(&Metric::Temperature);
                prefs = Settings {
                    auto_temperature: prefs.auto_temperature,
                    enhanced_monitoring: prefs.enhanced_monitoring,
                    language: prefs.language,
                    ..Settings::default()
                };
                if keep_temp {
                    prefs.order.insert(3, Metric::Temperature);
                }
            }
            50 => {
                if let Err(message) = integration::toggle_login() {
                    integration::notify(self.bar, message);
                }
                return;
            }
            #[cfg(not(feature = "store"))]
            51 => {
                self.monitoring();
                return;
            }
            52 => {
                integration::about(self.bar);
                return;
            }
            53 => {
                prefs.auto_temperature = !prefs.auto_temperature;
                prefs.sync_temperature(state(|s| s.history.latest().temp.is_some()));
            }
            41 => {
                unsafe {
                    DestroyWindow(self.bar);
                }
                return;
            }
            _ => return,
        }
        self.apply(prefs);
    }
    fn apply(self, prefs: Settings) {
        if state(|s| s.settings.wallpaper_tint != prefs.wallpaper_tint) {
            crate::material::schedule(prefs.wallpaper_tint);
        }
        if prefs.language != Language::current() {
            prefs.language.activate();
            unsafe {
                SetWindowTextW(self.card, wide(detail_title()).as_ptr());
            }
        }
        crate::sensors::configure(&prefs);
        if prefs.save(&data_dir().join("settings.json")).is_err() {
            unsafe {
                MessageBoxW(
                    self.bar,
                    wide(tr(
                        "Could not save settings. Changes will apply only to this session.",
                        "无法保存布局，本次更改仅对当前会话有效。",
                    ))
                    .as_ptr(),
                    crate::APP_TITLE,
                    MB_OK,
                );
            }
        }
        state(|s| {
            s.settings = prefs;
            s.hover = None;
        });
        self.sync();
    }
    fn dispatch(self, e: Event, rx: &mpsc::Receiver<(Sample, Details)>) {
        let x = e.lp as i16 as i32;
        let y = (e.lp >> 16) as i16 as i32;
        match e.msg {
            SAMPLE => {
                while let Ok((reading, info)) = rx.try_recv() {
                    state(|s| {
                        if s.drag.is_none() {
                            s.settings.sync_temperature(reading.temp.is_some());
                        }
                        if s.selected == info.metric && info.language == s.settings.language {
                            s.details = info;
                            s.scroll_by(0);
                        }
                        s.history.push(reading);
                    });
                }
                self.sync();
            }
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
                if e.msg == WM_SETTINGCHANGE && e.wp == SPI_SETDESKWALLPAPER as usize {
                    crate::material::schedule(state(|s| s.settings.wallpaper_tint));
                }
                let dark = theme();
                state(|s| s.dark = dark);
                if state(|s| s.selected.is_some()) {
                    panel_frame(self.card, state(|s| s.view(true).dark));
                }
                self.sync();
            }
            WM_MOUSEMOVE if e.hwnd == self.bar && state(|s| s.drag.is_some()) => self.move_drag(),
            WM_LBUTTONUP | WM_CAPTURECHANGED if e.hwnd == self.bar => self.end_drag(),
            WM_MOUSEMOVE if e.hwnd == self.bar => {
                let changed = state(|s| {
                    let h = s.bar_hit(x, y);
                    let old = std::mem::replace(&mut s.hover, h);
                    old != h
                });
                if changed {
                    invalidate(self.bar);
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.bar,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        KillTimer(self.bar, SWITCH_TIMER);
                        if state(|s| {
                            s.settings.glide
                                && s.selected.is_some()
                                && s.hover
                                    .is_some_and(|i| s.settings.order.get(i).copied() != s.selected)
                        }) {
                            SetTimer(self.bar, SWITCH_TIMER, 165, None);
                        }
                        TrackMouseEvent(&mut t);
                    }
                }
            }
            WM_TIMER if e.wp == SWITCH_TIMER => {
                unsafe {
                    KillTimer(self.bar, SWITCH_TIMER);
                }
                if let Some(i) =
                    state(|s| s.hover.filter(|_| s.selected.is_some() && s.settings.glide))
                {
                    self.show_item(i, false);
                }
            }
            WM_MOUSEMOVE if e.hwnd == self.card => {
                let changed = state(|s| {
                    let chart = if s
                        .selected
                        .and_then(|m| paint::classic_height(s.settings.style, m))
                        .is_some()
                    {
                        paint::CLASSIC_CHART_Y - 5..=paint::CLASSIC_CHART_Y + 77
                    } else {
                        115..=217
                    };
                    let pos = ((18..=318).contains(&s.logical(x))
                        && s.logical(y) >= paint::HEADER
                        && chart.contains(&(s.logical(y) + s.scroll)))
                    .then_some(s.logical(x) - 18);
                    s.inspection.hover(&s.history, pos)
                });
                if changed {
                    invalidate(self.card);
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: self.card,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        TrackMouseEvent(&mut track);
                    }
                }
            }
            LEAVE if e.hwnd == self.card => {
                state(|s| s.inspection = Inspection::default());
                invalidate(self.card);
            }
            LEAVE => {
                unsafe {
                    KillTimer(self.bar, SWITCH_TIMER);
                }
                state(|s| s.hover = None);
                invalidate(self.bar);
            }
            WM_LBUTTONDOWN if e.hwnd == self.bar => {
                if e.wp & 8 != 0 {
                    self.start_drag(x, y);
                } else if let Some(i) = state(|s| s.bar_hit(x, y)) {
                    self.show_item(i, true);
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = state(|s| (s.logical(x), s.logical(y)));
                if y < 45 && (260..297).contains(&x) {
                    state(|s| s.pinned = !s.pinned);
                    invalidate(self.card);
                } else if y < 45 && x >= 297 {
                    self.close_card();
                } else if state(|s| {
                    s.selected == Some(Metric::Network)
                        && s.settings.style == Style::Classic
                        && s.inspection.x.is_none()
                        && y >= paint::HEADER
                        && (paint::gateway_hit(x, y + s.scroll)
                            || paint::addresses_hit(x, y + s.scroll))
                }) {
                    state(|s| {
                        if paint::addresses_hit(x, y + s.scroll) {
                            s.addresses = !s.addresses;
                        } else {
                            s.gateway.toggle();
                        }
                    });
                    invalidate(self.card);
                } else if state(|s| {
                    s.selected == Some(Metric::Cpu)
                        && !cfg!(feature = "store")
                        && s.settings.style == Style::Classic
                        && s.inspection.x.is_none()
                        && y >= paint::HEADER
                        && paint::temperature_hit(x, y + s.scroll)
                }) {
                    if state(|s| s.history.latest().temp.is_some()) {
                        state(|s| s.temperature_chart = !s.temperature_chart);
                    } else {
                        #[cfg(not(feature = "store"))]
                        self.monitoring();
                    }
                    invalidate(self.card);
                }
            }
            WM_RBUTTONUP if e.hwnd == self.bar => self.menu(x, y),
            WM_MOUSEWHEEL | WM_KEYDOWN
                if e.hwnd == self.card
                    && (e.msg == WM_MOUSEWHEEL || matches!(e.wp, 33 | 34 | 35 | 36 | 38 | 40)) =>
            {
                state(|s| {
                    let delta = if e.msg == WM_MOUSEWHEEL {
                        -((e.wp >> 16) as i16 as i32) * 72 / 120
                    } else {
                        match e.wp {
                            33 => -s.panel_height + 65,
                            34 => s.panel_height - 65,
                            35 => 100000,
                            36 => -100000,
                            38 => -24,
                            _ => 24,
                        }
                    };
                    s.scroll_by(delta);
                    s.inspection = Inspection::default();
                });
                invalidate(self.card);
            }
            WM_KEYDOWN if e.wp == 27 => self.close_card(),
            WM_KEYDOWN if matches!(e.wp, 37 | 39) => {
                if let Some(i) = state(|s| {
                    let i = s
                        .settings
                        .order
                        .iter()
                        .position(|m| Some(*m) == s.selected)?;
                    let n = s.settings.order.len();
                    Some((i + if e.wp == 37 { n - 1 } else { 1 }) % n)
                }) {
                    self.show_item(i, false);
                }
            }
            WM_ACTIVATE
                if e.hwnd == self.card
                    && e.wp & 0xffff == 0
                    && e.lp as HWND != self.bar
                    && !state(|s| s.pinned) =>
            {
                self.close_card()
            }
            WM_CLOSE if e.hwnd == self.bar => unsafe {
                DestroyWindow(self.bar);
            },
            WM_CLOSE => self.close_card(),
            _ => {}
        }
    }
}

fn popup_menu(bar: HWND, p: &Settings, index: Option<usize>) -> usize {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        let add = |parent, id, label: &str, checked, enabled| {
            let flags = if checked { MF_CHECKED } else { 0 } | if enabled { 0 } else { MF_GRAYED };
            AppendMenuW(parent, flags, id, wide(label).as_ptr());
        };
        let submenu = |title: &str| {
            let item = CreatePopupMenu();
            AppendMenuW(menu, MF_POPUP, item as usize, wide(title).as_ptr());
            item
        };
        let style = submenu(tr("Taskbar style", "任务栏样式"));
        add(
            style,
            19,
            tr("Classic menu bar", "经典菜单栏"),
            p.style == Style::Classic,
            true,
        );
        add(
            style,
            15,
            tr("Two rows", "双排图标"),
            p.style == Style::Stack,
            true,
        );
        add(
            style,
            6,
            tr("Single row", "单行图标"),
            p.style == Style::Strip,
            true,
        );
        for (i, name) in [
            tr("Minimal", "极简"),
            tr("Compact", "紧凑"),
            tr("Trends", "带趋势图"),
        ]
        .iter()
        .enumerate()
        {
            add(style, i + 1, name, p.style as usize == i, true);
        }
        add(style, 4, tr("Monochrome", "单色显示"), p.mono, true);
        add(
            style,
            5,
            tr("Switch panels on hover", "展开后悬停切换"),
            p.glide,
            true,
        );
        let theme = submenu(tr("Appearance", "外观"));
        for (i, name) in [
            tr("System", "跟随系统"),
            tr("Light", "浅色"),
            tr("Dark", "深色"),
        ]
        .iter()
        .enumerate()
        {
            add(theme, 7 + i, name, p.theme as usize == i, true);
        }
        AppendMenuW(theme, MF_SEPARATOR, 0, null());
        add(theme, 16, tr("Rounded border", "圆角边框"), p.frame, true);
        add(
            theme,
            17,
            tr("Column dividers", "列间分隔线"),
            p.dividers,
            true,
        );
        add(
            theme,
            18,
            tr("Row dividers", "行间分隔线"),
            p.row_dividers,
            true,
        );
        add(
            theme,
            32,
            tr("Tint panels from wallpaper", "面板跟随壁纸取色"),
            p.wallpaper_tint,
            true,
        );
        let language = submenu("Language / 语言");
        add(
            language,
            33,
            "English",
            p.language == Language::English,
            true,
        );
        add(
            language,
            34,
            "简体中文",
            p.language == Language::Chinese,
            true,
        );
        let dock = submenu(tr("Position", "停靠位置"));
        for (i, name) in [
            tr("Left edge", "任务栏左端"),
            tr("Center in left space", "左侧空白区居中"),
            tr("Near Start", "靠近开始按钮"),
            tr("Float at top", "顶部悬浮"),
        ]
        .iter()
        .enumerate()
        {
            add(dock, i + 10, name, p.dock as usize == i, true);
        }
        if p.position.is_some() {
            add(
                dock,
                14,
                tr("Last custom position", "上次拖动位置"),
                p.dock == Dock::Free,
                true,
            );
        }
        AppendMenuW(dock, MF_SEPARATOR, 0, null());
        add(
            dock,
            0,
            tr("Ctrl + drag to move", "Ctrl + 左键拖动定位"),
            false,
            false,
        );
        let items = submenu(tr("Metrics", "显示项目"));
        for (i, m) in ALL.iter().enumerate() {
            if cfg!(feature = "store") && *m == Metric::Temperature {
                continue;
            }
            let shown = p.order.contains(m);
            let label = if *m == Metric::Temperature {
                tr("CPU temperature (separate column)", "CPU 温度（独立一栏）")
            } else {
                m.name()
            };
            add(items, i + 20, label, shown, !shown || p.order.len() > 1);
        }
        if let Some(i) = index {
            let moves = submenu(&tr_format!("Move “{}”", "移动「{}」", p.order[i].name()));
            add(moves, 30, tr("Move left", "左移一位"), false, i > 0);
            add(
                moves,
                31,
                tr("Move right", "右移一位"),
                false,
                i + 1 < p.order.len(),
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        #[cfg(not(feature = "store"))]
        {
            let thermal = submenu(tr("Enhanced monitoring", "增强监控"));
            add(
                thermal,
                51,
                tr(
                    "CPU temperature and per-process speeds…",
                    "CPU 温度和进程网速…",
                ),
                crate::thermal::enabled(),
                true,
            );
            add(
                thermal,
                53,
                tr("Add a column when available", "有读数时自动增加独立一栏"),
                p.auto_temperature,
                true,
            );
        }
        if !cfg!(feature = "store") {
            add(
                menu,
                50,
                tr("Start Pulse at sign-in", "登录时启动 Pulse"),
                integration::login_enabled().unwrap_or(false),
                true,
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        add(menu, 40, tr("Reset layout", "恢复默认布局"), false, true);
        add(
            menu,
            52,
            tr("About && licensing…", "关于与授权…"),
            false,
            true,
        );
        add(
            menu,
            41,
            if cfg!(feature = "store") {
                tr("Exit Pulse Metrics", "退出 Pulse Metrics")
            } else {
                tr("Exit Pulse Rust", "退出 Pulse Rust")
            },
            false,
            true,
        );
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(bar);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            bar,
            null(),
        );
        DestroyMenu(menu);
        id as usize
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => 0,
        // Keep the DWM shadow but prevent USER32 painting a resize frame on activation.
        WM_NCPAINT => 0,
        WM_NCACTIVATE => unsafe { DefWindowProcW(hwnd, msg, wp, -1) },
        WM_NCHITTEST => HTCLIENT as LRESULT,
        WM_PAINT => {
            let card = unsafe { !GetWindow(hwnd, GW_OWNER).is_null() };
            STATE.with_borrow(|slot| {
                if let Some(s) = slot {
                    paint::paint(hwnd, &s.view(card), card);
                }
            });
            0
        }
        WM_ERASEBKGND => 1,
        WM_DESTROY => {
            if unsafe { GetWindow(hwnd, GW_OWNER).is_null() } {
                unsafe {
                    PostQuitMessage(0);
                }
            }
            0
        }
        WM_CLOSE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_TIMER | WM_RBUTTONUP
        | WM_KEYDOWN | WM_ACTIVATE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED
        | WM_MOUSEMOVE | WM_MOUSEWHEEL | LEAVE | SAMPLE => {
            EVENTS.with_borrow_mut(|q| q.push_back(Event { hwnd, msg, wp, lp }));
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
fn detail_title() -> &'static str {
    if cfg!(feature = "store") {
        tr("Pulse Metrics · Details", "Pulse Metrics · 详情")
    } else {
        tr("Pulse Rust · Details", "Pulse Rust · 详情")
    }
}

#[cfg(not(feature = "store"))]
fn enable_sensors(bar: HWND, requested: bool) -> bool {
    let active = requested && (!crate::thermal::missing() || integration::install_sensors(bar));
    crate::thermal::configure(active);
    active
}

pub fn run() {
    // SAFETY: all window handles and the message queue are owned by this thread.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mutex = CreateMutexW(null(), 0, w!("Local\\PulseRust.Main.v1"));
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let dpi = GetDpiForSystem() as i32;
        let path = data_dir().join("settings.json");
        let mut settings = Settings::load(&path);
        if cfg!(feature = "store") {
            settings.remove_sensor_options();
        }
        if !path.exists() {
            settings.choose_style(Style::Classic, crate::sensors::has_battery());
        }
        settings.language.activate();
        crate::sensors::configure(&settings);
        crate::material::schedule(settings.wallpaper_tint);
        if std::env::args().any(|arg| arg == "--top") {
            settings.dock = Dock::Top;
        }
        let init = State {
            gateway: Default::default(),
            addresses: false,
            temperature_chart: false,
            scroll: 0,
            panel_height: 0,
            details: Details::default(),
            pinned: false,
            layout: layout(&settings, dpi),
            settings,
            history: History::default(),
            selected: None,
            hover: None,
            drag: None,
            inspection: Inspection::default(),
            dpi,
            dark: theme(),
        };
        STATE.set(Some(init));
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: w!("PulseRustView"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return;
        }
        let make = |title, owner: HWND| {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                class.lpszClassName,
                title,
                WS_POPUP | if owner.is_null() { 0 } else { WS_THICKFRAME },
                0,
                0,
                0,
                0,
                owner,
                null_mut(),
                instance,
                null(),
            )
        };
        let bar = make(crate::APP_TITLE, null_mut());
        let card = make(wide(detail_title()).as_ptr(), bar);
        if bar.is_null() || card.is_null() {
            return;
        }
        let windows = Windows { bar, card };
        #[cfg(not(feature = "store"))]
        if let Some(enabled) = state(|s| s.settings.enhanced_monitoring) {
            crate::thermal::configure(enabled);
        } else {
            let requested = integration::choose_monitoring(bar, false).unwrap_or(false);
            let active = enable_sensors(bar, requested);
            let mut prefs = state(|s| s.settings.clone());
            prefs.enhanced_monitoring = Some(active);
            windows.apply(prefs);
        }
        windows.sync();
        let (tx, rx) = mpsc::sync_channel(2);
        let (stop, quit) = mpsc::channel();
        let dest = bar as usize;
        let worker = std::thread::spawn(move || {
            let mut sensors = Sensors::default();
            let mut reader = details::Reader::default();
            loop {
                let start = std::time::Instant::now();
                crate::material::refresh();
                let mut panel = Details::current();
                if panel.language != Language::current() {
                    panel.language.activate();
                    // Disk and battery rows include translated labels.
                    reader = details::Reader::default();
                }
                let sample = sensors.sample(&mut panel);
                if tx.try_send((sample, reader.read(&sample, panel))).is_ok()
                    && PostMessageW(dest as HWND, SAMPLE, 0, 0) == 0
                {
                    break;
                }
                if quit
                    .recv_timeout(Duration::from_secs(1).saturating_sub(start.elapsed()))
                    .is_ok()
                {
                    break;
                }
            }
        });
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while let Some(e) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
                windows.dispatch(e, &rx);
            }
        }
        let _ = stop.send(());
        let _ = worker.join();
        CloseHandle(mutex);
    }
}
