//! GDI back buffer. All drawing and GDI object lifetimes are confined to the UI thread.
use crate::i18n::tr;
use crate::model::{History, Layout, Metric, Metric::*, Settings, Style, value};
use crate::{
    details::{self, Details},
    icons::{self, Icon},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::*,
        UI::WindowsAndMessaging::GetClientRect,
    },
    core::w,
};

pub const FRAME_RADIUS: i32 = 14;
mod classic;
#[cfg(test)]
mod store_previews;
pub use classic::{
    CLASSIC_CHART_Y, addresses_hit, classic_height, content_height, gateway_hit, temperature_hit,
};
pub const HEADER: i32 = 40;

pub fn px(n: i32, dpi: i32) -> i32 {
    (n * dpi + n.signum() * 48) / 96
}
fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}
pub struct View<'a> {
    pub addresses: bool,
    pub gateway: details::gateway::Report,
    pub temperature_chart: bool,
    #[cfg(not(feature = "store"))]
    pub thermal: crate::thermal::Status,
    pub scroll: i32,
    pub details: &'a Details,
    pub pinned: bool,
    pub history: &'a History,
    pub settings: &'a Settings,
    pub layout: &'a Layout,
    pub selected: Option<Metric>,
    pub hover: Option<usize>,
    pub scrub: Option<i32>,
    pub dark: bool,
    pub dpi: i32,
}
// Create only the fonts actually used. Keep bar and detail handles separate so
// opening a popup cannot evict the bar's fonts. All use stays on the paint thread.
#[derive(Default)]
struct Fonts {
    dpi: i32,
    classic: bool,
    handles: [HFONT; 9],
}
impl Drop for Fonts {
    fn drop(&mut self) {
        for handle in self.handles {
            if !handle.is_null() {
                unsafe {
                    DeleteObject(handle);
                }
            }
        }
    }
}
thread_local! {
    static FONTS:std::cell::RefCell<[Fonts;2]>=Default::default();
}
pub fn release_detail_fonts() {
    FONTS.with_borrow_mut(|cache| cache[1] = Fonts::default());
}
fn font_at(id: usize, dpi: i32, detail: bool, classic: bool) -> HFONT {
    FONTS.with_borrow_mut(|cache| {
        let set = &mut cache[detail as usize];
        if (set.dpi, set.classic) != (dpi, classic) {
            *set = Fonts {
                dpi,
                classic,
                ..Default::default()
            };
        }
        let slot = &mut set.handles[id];
        if slot.is_null() {
            let (sz, zh, weight) = [
                (10, false, 600),
                (if classic { 13 } else { 12 }, false, 600),
                (if detail { 16 } else { 15 }, false, 600),
                (34, false, 600),
                (21, false, 600),
                (
                    if classic { 11 } else { 10 },
                    true,
                    if classic { 400 } else { 600 },
                ),
                (if classic { 13 } else { 12 }, true, 400),
                (if detail { 16 } else { 15 }, true, 600),
                (13, false, 400),
            ][id];
            *slot = unsafe {
                CreateFontW(
                    -px(sz, dpi),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET.into(),
                    0,
                    0,
                    if detail {
                        ANTIALIASED_QUALITY
                    } else {
                        CLEARTYPE_QUALITY
                    }
                    .into(),
                    0,
                    if zh {
                        w!("Microsoft YaHei UI")
                    } else if detail && weight == 600 {
                        w!("Segoe UI Semibold")
                    } else {
                        w!("Segoe UI")
                    },
                )
            };
        }
        *slot
    })
}
struct Canvas {
    dc: HDC,
    dpi: i32,
    dark: bool,
    ink: u32,
    dim: u32,
    line: u32,
    detail: bool,
    classic: bool,
}
impl Canvas {
    fn soft(&self, c: u32) -> u32 {
        let base = if self.dark {
            0x171f2d_u32
        } else {
            0xffffff_u32
        };
        let alpha = if self.dark { 19 } else { 10 };
        [0, 8, 16].into_iter().fold(0, |sum, n| {
            sum | ((((base >> n & 255) * (100 - alpha) + (c >> n & 255) * alpha) / 100) << n)
        })
    }
    fn pill(&self, r: [i32; 4], radius: i32, c: u32) {
        icons::rounded(self.dc, r.map(|n| self.p(n)), self.p(radius), c);
    }
    fn icon(&self, i: Icon, x: i32, y: i32, size: i32, c: u32) {
        icons::icon(self.dc, i, self.p(x), self.p(y), self.p(size), c);
    }
    fn accent(&self, m: Metric) -> u32 {
        let colors = if self.dark {
            [
                0x7bb8ff, 0x53dbc8, 0xc7acff, 0xffaa72, 0x5bd8a5, 0xffc776, 0x40d873,
            ]
        } else {
            [
                0x1865bf, 0x007a70, 0x763ece, 0xc25018, 0x008359, 0xa95900, 0x00844c,
            ]
        };
        colors[m as usize]
    }
    fn p(&self, n: i32) -> i32 {
        px(n, self.dpi)
    }
    fn rect(&self, [x, y, w, h]: [i32; 4]) -> RECT {
        RECT {
            left: self.p(x),
            top: self.p(y),
            right: self.p(x + w),
            bottom: self.p(y + h),
        }
    }
    fn fill(&self, r: [i32; 4], c: u32) {
        self.fill_pixels(self.rect(r), c);
    }
    fn fill_pixels(&self, rect: RECT, c: u32) {
        unsafe {
            SetDCBrushColor(self.dc, rgb(c));
            FillRect(self.dc, &rect, GetStockObject(DC_BRUSH));
        }
    }
    fn text(&self, r: [i32; 4], s: &str, font: usize, color: u32, align: u32) {
        let chars: Vec<_> = s.encode_utf16().collect();
        unsafe {
            let id = if font <= 2 && s.chars().any(|ch| ch as u32 >= 0x3000) {
                font + 5
            } else {
                font
            };
            SelectObject(self.dc, font_at(id, self.dpi, self.detail, self.classic));
            SetTextColor(self.dc, rgb(color));
            DrawTextW(
                self.dc,
                chars.as_ptr(),
                chars.len() as i32,
                &mut self.rect(r),
                align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
        }
    }
    fn line_chart(
        &self,
        r: [i32; 4],
        values: &[Option<f64>],
        limit: usize,
        scale: f64,
        color: u32,
        cursor: Option<usize>,
    ) {
        crate::chart::Line {
            rect: r.map(|p| self.p(p)),
            slots: limit,
            max: scale,
            color,
            dpi: self.dpi,
            cursor,
        }
        .draw(self.dc, values);
    }
    fn trend(&self, v: &View, m: Metric, rect: [i32; 4], color: u32) {
        let points: Vec<_> = v
            .history
            .0
            .iter()
            .skip(v.history.0.len().saturating_sub(16))
            .map(|s| s.values(m)[0])
            .collect();
        let max = points.iter().flatten().copied().fold(20., f64::max);
        self.line_chart(rect, &points, 16, max, color, None);
    }
    fn dividers(&self, layout: &Layout) {
        let height = self.p(layout.height);
        let inset = (height * 45 + 100) / 200;
        // Use physical pixels to keep each rule equally thin at fractional DPI.
        let width = (self.dpi / 96).max(1);
        let color = if self.dark { 0x3f4c60 } else { 0xcdd6e2 };
        for x in layout.column_boundaries() {
            let left = self.p(x) - width / 2;
            let rect = RECT {
                left,
                top: inset,
                right: left + width,
                bottom: height - inset,
            };
            self.fill_pixels(rect, color);
        }
    }
    fn row_dividers(&self, layout: &Layout) {
        let thickness = (self.dpi / 96).max(1);
        let top = (self.p(layout.height) - thickness) / 2;
        let color = if self.dark { 0x354257 } else { 0xd8dfe9 };
        for cell in layout.split_columns() {
            let left = self.p(cell.x);
            let right = self.p(cell.x + cell.width);
            // Leave 15% clear on both sides, away from the vertical dividers.
            let margin = ((right - left) * 15 + 50) / 100;
            self.fill_pixels(
                RECT {
                    left: left + margin,
                    top,
                    right: right - margin,
                    bottom: top + thickness,
                },
                color,
            );
        }
    }
    fn bar(&self, v: &View) {
        if v.settings.dividers {
            self.dividers(v.layout);
        }
        if v.settings.row_dividers {
            self.row_dividers(v.layout);
        }
        let sample = v.history.latest();
        let mini = v.layout.style == Style::Mini;
        for (index, &m) in v.settings.order.iter().enumerate() {
            let crate::model::Cell {
                x,
                y,
                width,
                height,
            } = v.layout.cells[index];
            let color = if v.settings.mono {
                self.dim
            } else {
                self.accent(m)
            };
            if v.selected == Some(m) || v.hover == Some(index) {
                let inset = if height < 24 { 1 } else { 3 };
                self.pill(
                    [x + 1, y + inset, width - 2, height - 2 * inset],
                    6,
                    self.soft(color),
                );
            }
            let [a, b] = sample.values(m);
            if v.layout.style == Style::Classic {
                self.classic_item(v, index, &sample);
                continue;
            }
            if v.layout.style == Style::Stack {
                if m.pair() {
                    for (row, n) in [a, b].into_iter().enumerate() {
                        let top = y + row as i32 * height / 2;
                        if m == Network {
                            let arrow = if row == 0 { Icon::Down } else { Icon::Up };
                            self.icon(arrow, x + 2, top + 2, 15, color);
                        } else {
                            self.text(
                                [x + 1, top, 16, height / 2],
                                ["R", "W"][row],
                                0,
                                color,
                                DT_CENTER,
                            );
                        }
                        self.text(
                            [x + 17, top, width - 19, height / 2],
                            &value(m, n, true),
                            1,
                            self.ink,
                            DT_LEFT,
                        );
                    }
                } else {
                    self.icon(Icon::Metric(m), x + 3, y + 2, 15, color);
                    self.text(
                        [x + 20, y, width - 20, 19],
                        &value(m, a, true),
                        1,
                        self.ink,
                        DT_LEFT,
                    );
                    // An unpaired metric has a spare row for its recent trend.
                    if height == Style::Stack.height() {
                        self.trend(v, m, [x + 5, y + 22, width - 11, 11], color);
                    }
                }
                continue;
            }
            if v.layout.style == Style::Strip {
                if m == Network {
                    for (dx, arrow, n) in [(1, Icon::Down, a), (47, Icon::Up, b)] {
                        self.icon(arrow, x + dx, y + 8, 14, color);
                        self.text(
                            [x + dx + 13, y, 33, height],
                            &value(Network, n, true),
                            1,
                            self.ink,
                            DT_LEFT,
                        );
                    }
                } else {
                    let num = if m == Disk {
                        a.zip(b).map(|(a, b)| a + b)
                    } else {
                        a
                    };
                    self.icon(Icon::Metric(m), x + 4, y + 7, 16, color);
                    self.text(
                        [x + 22, y, width - 22, height],
                        &value(m, num, true),
                        1,
                        self.ink,
                        DT_LEFT,
                    );
                }
                continue;
            }
            if m == Network {
                for (y, arrow, num) in [(y + 2, "↓", a), (y + 19, "↑", b)] {
                    self.text([x + 1, y, 16, 17], arrow, 1, color, DT_CENTER);
                    self.text(
                        [x + 16, y, width - 20, 17],
                        &value(m, num, mini),
                        1,
                        self.ink,
                        DT_RIGHT,
                    );
                }
            } else {
                let num = if m == Disk {
                    a.zip(b).map(|(r, w)| r + w)
                } else {
                    a
                };
                let graph = v.layout.style == Style::Graph && matches!(m, Cpu | Memory | Gpu);
                let box_w = if graph { 44 } else { width };
                self.text([x, y + 2, box_w, 14], m.label(), 0, color, DT_CENTER);
                self.text(
                    [x, y + 15, box_w, 20],
                    &value(m, num, mini),
                    if mini || m == Disk { 1 } else { 2 },
                    self.ink,
                    DT_CENTER,
                );
                if graph {
                    self.trend(v, m, [x + 45, y + 8, 27, 20], color);
                }
            }
        }
    }
    fn detail(&self, v: &View, m: Metric) {
        if classic_height(v.settings.style, m).is_some() {
            self.classic_panel(v, m);
            return;
        }
        let slots = v.history.slots();
        let cursor = v.scrub.and_then(|x| v.history.index_at(x, 300));
        let s = cursor.map_or_else(|| v.history.latest(), |i| v.history.0[i]);
        let [a, b] = s.values(m);
        let c = self.accent(m);
        let alt = self.accent(Cpu);
        let primary: Vec<_> = v.history.0.iter().map(|p| p.values(m)[0]).collect();
        let secondary: Vec<_> = v.history.0.iter().map(|p| p.values(m)[1]).collect();
        let peak = |v: &[Option<f64>]| v.iter().flatten().copied().reduce(f64::max);
        let high = peak(&primary);
        let other = peak(&secondary);
        let scale = if m.pair() {
            (high.unwrap_or(0.).max(other.unwrap_or(0.)) * 1.12).max(1.)
        } else if m == Temperature {
            125.
        } else if m == Memory {
            100.
        } else {
            ((high.unwrap_or(0.) / 10.).ceil() * 10.).clamp(10., 100.)
        };
        self.pill([16, 10, 29, 29], 9, self.soft(c));
        self.icon(Icon::Metric(m), 21, 15, 19, c);
        self.text([54, 10, 115, 28], m.name(), 2, self.ink, DT_LEFT);
        let [h, min, sec] = s.clock;
        let stamp = format!("{h:02}:{min:02}:{sec:02}");
        let temp = s
            .temp
            .filter(|_| m == Cpu)
            .map(|t| tr_format!("Pkg {t:.0}°C", "封装 {t:.0}°C"));
        self.text(
            [166, 12, 84, 24],
            if cursor.is_some() {
                &stamp
            } else if let Some(label) = &temp {
                label
            } else if a.is_none() && b.is_none() {
                tr("Waiting", "等待采样")
            } else {
                tr("●  Live", "●  实时")
            },
            1,
            if cursor.is_some() { self.dim } else { c },
            DT_RIGHT,
        );
        if v.pinned {
            self.pill([266, 11, 26, 26], 8, self.soft(c));
        }
        self.icon(Icon::Pin, 270, 15, 18, if v.pinned { c } else { self.dim });
        self.icon(Icon::Close, 299, 14, 20, self.dim);
        let labels = if m == Network {
            [tr("Download", "下载"), tr("Upload", "上传")]
        } else {
            [tr("Read", "读取"), tr("Write", "写入")]
        };
        if m.pair() {
            for (x, i, n, color) in [(18, 0, a, c), (174, 1, b, alt)] {
                self.text(
                    [x, 44, 146, 19],
                    &format!("{}  {}", if i == 0 { "↓" } else { "↑" }, labels[i]),
                    1,
                    color,
                    DT_LEFT,
                );
                self.text([x, 62, 146, 32], &value(m, n, false), 4, self.ink, DT_LEFT);
            }
        } else {
            self.text([16, 41, 172, 58], &value(m, a, false), 3, self.ink, DT_LEFT);
            if high.is_some() {
                let avg =
                    primary.iter().flatten().sum::<f64>() / primary.iter().flatten().count() as f64;
                self.text(
                    [180, 47, 138, 21],
                    &tr_format!("Avg   {}", "平均   {}", value(m, Some(avg), false)),
                    1,
                    self.dim,
                    DT_RIGHT,
                );
                self.text(
                    [180, 70, 138, 21],
                    &tr_format!("Peak   {}", "峰值   {}", value(m, high, false)),
                    1,
                    c,
                    DT_RIGHT,
                );
            }
        }
        self.text(
            [18, 99, 136, 20],
            &value(m, Some(scale), false),
            0,
            self.dim,
            DT_LEFT,
        );
        let duration = tr_format!("Last {} samples", "最近 {} 次采样", primary.len());
        self.text(
            [158, 99, 160, 20],
            if cursor.is_some() {
                tr("History", "回看中")
            } else {
                &duration
            },
            0,
            self.dim,
            DT_RIGHT,
        );
        for j in 0..4 {
            for i in 0..50 {
                self.fill([18 + i * 6, 124 + j * 28, 3, 1], self.line);
            }
        }
        if let Some(i) = cursor {
            let x = 18 + ((slots - primary.len() + i) * 300 / (slots - 1)) as i32;
            self.fill([x, 124, 1, 84], self.dim);
        }
        self.line_chart([18, 124, 300, 84], &primary, slots, scale, c, cursor);
        if m.pair() {
            self.line_chart([18, 124, 300, 84], &secondary, slots, scale, alt, cursor);
        }
        if a.is_none() && b.is_none() {
            self.text(
                [18, 148, 300, 30],
                tr("No readings", "暂无读数"),
                1,
                self.dim,
                DT_CENTER,
            );
        }
        if let Some(first) = v.history.0.front() {
            let label = |s: &crate::model::Sample| {
                format!("{:02}:{:02}:{:02}", s.clock[0], s.clock[1], s.clock[2])
            };
            if primary.len() > 5 {
                let left = 18 + ((slots - primary.len()) * 300 / (slots - 1)) as i32;
                self.text([left, 211, 65, 17], &label(first), 0, self.dim, DT_LEFT);
            }
            self.text(
                [237, 211, 81, 17],
                &label(&v.history.latest()),
                0,
                self.dim,
                DT_RIGHT,
            );
        }
        match m {
            Cpu if s.core_count > 0 => {
                let n = s.core_count;
                let count = std::thread::available_parallelism()
                    .map(usize::from)
                    .unwrap_or(n);
                let label = if count > 32 {
                    tr_format!("Logical CPUs · {n} groups", "逻辑处理器 · {n} 组")
                } else {
                    tr_format!("Logical CPUs · {n}", "逻辑处理器 · {n}")
                };
                self.text([18, 238, 184, 22], &label, 1, self.dim, DT_LEFT);
                let peak = s.cores[..n].iter().max().copied().unwrap_or_default();
                self.text(
                    [202, 238, 116, 22],
                    &tr_format!("Peak {peak}%", "最高 {peak}%"),
                    1,
                    self.ink,
                    DT_RIGHT,
                );
                for (i, busy) in s.cores.iter().enumerate().take(n) {
                    let x = 18 + (300 * i / n) as i32;
                    let w = (300 / n) as i32 - 3;
                    let h = (26 * i32::from(*busy) + 50) / 100;
                    self.pill([x, 267, w, 26], 3, self.line);
                    if h > 0 {
                        self.pill([x, 293 - h, w, h], 3, c);
                    }
                }
            }
            Memory if s.ram.is_some() => {
                let [free, total] = s.memory_gib;
                self.text(
                    [18, 240, 165, 25],
                    &tr_format!("Used  {:.2} GiB", "已用  {:.2} GiB", total - free),
                    1,
                    self.ink,
                    DT_LEFT,
                );
                self.text(
                    [180, 240, 138, 25],
                    &tr_format!("Free  {free:.2} GiB", "可用  {free:.2} GiB"),
                    1,
                    self.dim,
                    DT_RIGHT,
                );
                self.pill([18, 276, 300, 8], 4, self.line);
                self.pill(
                    [18, 276, (s.ram.unwrap_or_default() * 3.).round() as i32, 8],
                    4,
                    c,
                );
            }
            Network | Disk => {
                for (x, i, num) in [(18, 0, high), (174, 1, other)] {
                    self.text(
                        [x, 240, 145, 21],
                        &tr_format!("{} peak", "{}峰值", labels[i]),
                        1,
                        self.dim,
                        DT_LEFT,
                    );
                    self.text(
                        [x, 264, 145, 26],
                        &value(m, num, false),
                        2,
                        self.ink,
                        DT_LEFT,
                    );
                }
            }
            _ => {
                let info = match m {
                    Gpu => tr("Busiest GPU engine", "最忙的 GPU 引擎"),
                    Temperature if a.is_some() => tr("CPU package", "CPU 封装温度"),
                    Temperature => tr(
                        "Right-click the bar for sensor status",
                        "右键状态条查看 CPU 温度连接",
                    ),
                    _ => tr("Collecting data…", "正在采集数据…"),
                };
                self.text([18, 240, 300, 24], info, 1, self.dim, DT_LEFT);
                if let Some(low) = primary.iter().flatten().copied().reduce(f64::min) {
                    self.text(
                        [18, 265, 300, 28],
                        &tr_format!(
                            "Min {}   –   Max {}",
                            "最低 {}   –   最高 {}",
                            value(m, Some(low), false),
                            value(m, high, false)
                        ),
                        2,
                        self.ink,
                        DT_LEFT,
                    );
                }
            }
        }
        if m == Network {
            self.pill([14, 298, 308, 62], 10, self.soft(c));
            for (x, label, n) in [
                (25, tr("Received", "本次接收"), s.traffic[0]),
                (180, tr("Sent", "本次发送"), s.traffic[1]),
            ] {
                self.text([x, 305, 135, 20], label, 1, self.dim, DT_LEFT);
                self.text([x, 325, 135, 26], &details::size(n), 2, self.ink, DT_LEFT);
            }
        }
        if matches!(m, Cpu | Memory | Disk) {
            let label = match m {
                Cpu => tr("Processes · CPU usage", "进程 · CPU 占用"),
                Memory => tr("Processes · Private working set", "进程 · 专用工作集"),
                _ => tr("Fixed drives · Free / total", "固定磁盘 · 可用 / 总量"),
            };
            self.pill(
                [14, 305, 308, 113],
                12,
                if self.dark { 0x212c3e } else { 0xf1f5f9 },
            );
            self.text([26, 311, 285, 23], label, 1, self.dim, DT_LEFT);
            if cursor.is_some() || v.details.metric != Some(m) || v.details.rows.is_empty() {
                self.text(
                    [26, 350, 280, 30],
                    if cursor.is_some() {
                        tr(
                            "Move off the chart for live details",
                            "移出图表可查看当前明细",
                        )
                    } else {
                        tr("Loading live details…", "正在获取当前明细…")
                    },
                    1,
                    self.dim,
                    DT_CENTER,
                );
            } else {
                for (i, (name, val)) in v.details.rows.iter().take(3).enumerate() {
                    let y = 337 + i as i32 * 25;
                    self.text(
                        [26, y, if m == Disk { 45 } else { 169 }, 22],
                        name,
                        1,
                        self.ink,
                        DT_LEFT,
                    );
                    self.text(
                        [
                            if m == Disk { 72 } else { 196 },
                            y,
                            if m == Disk { 236 } else { 112 },
                            22,
                        ],
                        val,
                        1,
                        self.ink,
                        DT_RIGHT,
                    );
                }
            }
        }
    }
}

/// Called only for WM_PAINT on either of the two application windows.
pub fn paint(hwnd: HWND, view: &View, detail: bool) {
    // SAFETY: both DCs and all selected objects are local to this paint cycle.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let out = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let dc = CreateCompatibleDC(out);
        let visible = r.bottom;
        if detail {
            if let Some(full) = view
                .selected
                .and_then(|m| content_height(view.settings.style, m, view.details))
            {
                r.bottom = r.bottom.max(px(full, view.dpi));
            }
        }
        let bitmap = CreateCompatibleBitmap(out, r.right, r.bottom);
        if !dc.is_null() && !bitmap.is_null() {
            let old = SelectObject(dc, bitmap);
            let classic = detail
                && view
                    .selected
                    .and_then(|m| classic_height(view.settings.style, m))
                    .is_some();
            let orig = GetCurrentObject(dc, OBJ_FONT as u32);
            SetBkMode(dc, TRANSPARENT as i32);
            let dark = view.dark;
            let (ink, dim, line) = if classic && dark {
                (0xffffff, 0xdcdadd, 0x726f71)
            } else if dark {
                (0xf4f7ff, 0xb3bfd0, 0x344158)
            } else {
                (0x142033, 0x536579, 0xdde4ed)
            };
            let canvas = Canvas {
                dc,
                dpi: view.dpi,
                dark,
                ink,
                dim,
                line,
                detail,
                classic,
            };
            let bg = match (dark, detail || view.layout.floating || view.settings.frame) {
                (true, _) if classic => classic::DARK_BG,
                (true, true) => 0x171f2d,
                (false, true) => 0xfafcfe,
                (true, false) => 0x202020,
                (false, false) => 0xededed,
            };
            let rim = if dark { 0x465368 } else { 0xbfcada };
            let framed = !detail && view.settings.frame;
            SetDCBrushColor(dc, rgb(if framed { rim } else { bg }));
            FillRect(dc, &r, GetStockObject(DC_BRUSH));
            if framed {
                let edge = px(1, view.dpi);
                icons::rounded(
                    dc,
                    [edge, edge, r.right - 2 * edge, r.bottom - 2 * edge],
                    px(FRAME_RADIUS, view.dpi) - edge,
                    bg,
                );
            }
            if detail {
                if view.settings.wallpaper_tint {
                    crate::material::draw(hwnd, dc, r, dark);
                }
                if let Some(m) = view.selected {
                    canvas.detail(view, m)
                }
            } else {
                canvas.bar(view)
            }
            if visible < r.bottom {
                let header = px(HEADER, view.dpi).min(visible);
                let offset = px(view.scroll, view.dpi).min(r.bottom - visible);
                let available = visible - header;
                let thumb = available * available / (r.bottom - header);
                let y = header + offset + (available - thumb) * offset / (r.bottom - visible);
                canvas.fill_pixels(
                    RECT {
                        left: r.right - px(6, view.dpi),
                        top: y,
                        right: r.right - px(3, view.dpi),
                        bottom: y + thumb,
                    },
                    line,
                );
                BitBlt(out, 0, 0, r.right, header, dc, 0, 0, SRCCOPY);
                BitBlt(
                    out,
                    0,
                    header,
                    r.right,
                    available,
                    dc,
                    0,
                    header + offset,
                    SRCCOPY,
                );
            } else {
                BitBlt(out, 0, 0, r.right, visible, dc, 0, 0, SRCCOPY);
            }
            SelectObject(dc, orig);
            SelectObject(dc, old);
        }
        DeleteObject(bitmap);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}
