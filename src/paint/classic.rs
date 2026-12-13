//! Compact text widgets and the corresponding reference-inspired popovers.
use super::*;
use crate::model::{Power, Sample};

pub const CLASSIC_CHART_Y: i32 = 198;
pub(super) const DARK_BG: u32 = 0x343438;
const BLUE: u32 = 0x2097ff;
const RED: u32 = 0xff505b;
const GREEN: u32 = 0x37ce68;
const ORANGE: u32 = 0xff993e;
const TEMP_BOX: [i32; 4] = [167, 50, 151, 36];
const GATEWAY_BUTTON: [i32; 4] = [232, 480, 86, 24];
const ADDRESSES_BUTTON: [i32; 4] = [232, 706, 86, 24];
pub fn addresses_hit(x: i32, y: i32) -> bool {
    let [l, t, w, h] = ADDRESSES_BUTTON;
    (l..l + w).contains(&x) && (t..t + h).contains(&y)
}
fn address_value<'a>(show: bool, key: &str, value: &'a str) -> &'a str {
    if !show && matches!(key, "本机 IPv4" | "物理地址") && value != "—" {
        "••••••"
    } else {
        value
    }
}
pub fn gateway_hit(x: i32, y: i32) -> bool {
    let [l, t, w, h] = GATEWAY_BUTTON;
    (l..l + w).contains(&x) && (t..t + h).contains(&y)
}
pub fn temperature_hit(x: i32, y: i32) -> bool {
    let [a, b, w, h] = TEMP_BOX;
    (a..a + w).contains(&x) && (b..b + h).contains(&y)
}
fn temp_stats(h: &History) -> Option<String> {
    let mut values = h.0.iter().filter_map(|s| s.temp);
    let first = values.next()?;
    let (min, sum, max, n) = values.fold((first, first, first, 1), |(min, sum, max, n), t| {
        (min.min(t), sum + t, max.max(t), n + 1)
    });
    Some(format!(
        "最低 {min:.0}°C      平均 {:.1}°C      最高 {max:.0}°C",
        sum / n as f64
    ))
}

pub fn classic_height(style: Style, m: Metric) -> Option<i32> {
    if style != Style::Classic && !matches!(m, Battery | Gpu) {
        return None;
    }
    match m {
        Cpu => Some(746),
        Memory => Some(692),
        Disk => Some(800),
        Gpu => Some(618),
        Network => Some(865),
        Battery => Some(646),
        _ => None,
    }
}
pub fn content_height(style: Style, m: Metric, d: &Details) -> Option<i32> {
    let base = classic_height(style, m)?;
    let reserved = match m {
        Cpu => 2,
        Memory => 3,
        Disk => 6,
        Network => 5,
        Battery => 6,
        _ => 0,
    };
    Some(base + 23 * d.extra.len().saturating_sub(reserved) as i32)
}
fn or_dash<T>(n: Option<T>, f: impl FnOnce(T) -> String) -> String {
    n.map_or_else(|| "—".into(), f)
}
fn cpu_parts(s: &Sample) -> [Option<f64>; 3] {
    // Round the total first, then partition its tenths so display values add to 100.
    let busy = s.cpu.map(|c| (c * 10.).round());
    let kernel = s.kernel.map(|k| (k * 10.).round());
    [
        kernel,
        busy.zip(kernel).map(|(b, k)| b - k),
        busy.map(|b| 1000. - b),
    ]
    .map(|v| v.map(|x| x / 10.))
}
fn percent(v: Option<f64>) -> String {
    or_dash(v, |n| format!("{n:.1}%"))
}
fn power_state(p: Power) -> &'static str {
    match (p.charging, p.ac, p.percent) {
        (Some(true), _, _) => "正在充电",
        (_, Some(true), Some(100.)) => "已充满",
        (_, Some(true), _) => "已接电 · 未充电",
        (_, Some(false), _) => "使用电池",
        _ => "暂无电池数据",
    }
}
fn duration_label(p: Power) -> String {
    let time = if p.ac == Some(true) {
        if p.percent == Some(100.) {
            return "已充满".into();
        }
        if p.charging == Some(false) {
            return "未充电".into();
        }
        p.minutes_to_full()
    } else {
        p.remaining_min
    };
    or_dash(time, |t| match t {
        0 => "不足 1 分钟".into(),
        1..60 => format!("{t} 分钟"),
        _ => format!("{} 小时 {} 分", t / 60, t % 60),
    })
}
fn link(s: &Sample) -> &'static str {
    match (s.network_ok, s.wifi, s.wired) {
        (false, _, _) => "—",
        (_, true, true) => "Wi-Fi + 以太网",
        (_, true, _) => "Wi-Fi",
        (_, _, true) => "以太网",
        _ => "未连接",
    }
}

impl Canvas {
    fn palette(&self) -> (u32, u32, u32) {
        if self.dark {
            (BLUE, RED, GREEN)
        } else {
            (0x0878df, 0xda3448, 0x00824c)
        }
    }
    fn battery_gauge(&self, rect: [i32; 4], p: Power, large: bool) {
        let [x, y, w, h] = rect;
        let thickness = if large { 3 } else { 1 };
        let radius = if large { 10 } else { 3 };
        let bg = if self.dark { DARK_BG } else { 0xfafcfe };
        self.pill(
            [x + w + thickness, y + h / 3, thickness + 1, h / 3],
            thickness,
            self.dim,
        );
        self.pill(rect, radius, self.dim);
        let inner = |d| [x + d, y + d, w - 2 * d, h - 2 * d];
        self.pill(inner(thickness), radius - thickness, bg);
        let [u, v, a, b] = inner(thickness * 2);
        if let Some(level) = p.percent {
            let c = if level <= 15. {
                RED
            } else if large {
                GREEN
            } else {
                self.ink
            };
            let fill = (a as f64 * level / 100.).round() as i32;
            if fill > 0 {
                self.pill([u, v, fill, b], (radius - thickness * 2).max(1), c);
            }
            if p.ac == Some(true) {
                let color = if large || level < 55. { self.ink } else { bg };
                let size = if large { 32 } else { 12 };
                self.icon(
                    Icon::Plug,
                    x + (w - size) / 2,
                    y + (h - size) / 2,
                    size,
                    color,
                );
            }
        } else {
            self.text(rect, "—", 1, self.dim, DT_CENTER);
        }
    }
    pub(super) fn classic_item(&self, v: &View, index: usize, s: &Sample) {
        let cell = v.layout.cells[index];
        let (x, y, w, h) = (cell.x, cell.y, cell.width, cell.height);
        let m = v.settings.order[index];
        match m {
            Network => {
                let (blue, red, _) = self.palette();
                for (dy, color, n) in [(1, red, s.net[1]), (17, blue, s.net[0])] {
                    self.pill(
                        [x + 4, y + dy + 5, 6, 6],
                        3,
                        if v.settings.mono { self.dim } else { color },
                    );
                    self.text(
                        [x + 13, y + dy, w - 16, 16],
                        &value(m, n, false),
                        1,
                        self.ink,
                        DT_CENTER,
                    );
                }
            }
            Battery => self.battery_gauge([x + 5, y + 10, 26, 14], s.battery, false),
            _ => {
                let (label, num) = if m == Disk {
                    (
                        "DISK",
                        value(Cpu, s.system_drive.map(|d| d.used_percent()), false),
                    )
                } else {
                    (m.label(), value(m, s.values(m)[0], false))
                };
                self.text([x, y + 1, w, 13], label, 0, self.dim, DT_CENTER);
                self.text([x, y + 12, w, h - 12], &num, 2, self.ink, DT_CENTER);
            }
        }
    }
    fn section(&self, y: i32, title: &str) {
        let gap = title.chars().count() as i32 * 6 + 12;
        for (from, to) in [(16, 168 - gap), (168 + gap, 320)] {
            let top = self.p(y + 10);
            self.fill_pixels(
                RECT {
                    left: self.p(from),
                    top,
                    right: self.p(to),
                    bottom: top + (self.dpi / 96).max(1),
                },
                self.line,
            );
        }
        self.text([168 - gap, y, gap * 2, 21], title, 0, self.dim, DT_CENTER);
    }
    fn item(&self, y: i32, color: u32, label: &str, value: &str) {
        let x = if color != 0 {
            self.pill([19, y + 7, 9, 9], 3, color);
            35
        } else {
            19
        };
        self.text([x, y, 166 - x, 23], label, 1, self.ink, DT_LEFT);
        self.text([166, y, 151, 23], value, 1, self.ink, DT_RIGHT);
    }
    fn stat(&self, x: i32, y: i32, label: &str, value: &str) {
        self.text([x, y, 318 - x, 19], value, 1, self.ink, DT_LEFT);
        self.text([x, y + 17, 318 - x, 15], label, 0, self.dim, DT_LEFT);
    }
    fn summary(&self, v: &View, m: Metric, s: &Sample) {
        let (blue, red, _) = self.palette();
        let ring = |level: Option<f64>, segments: &[(f64, u32)]| {
            icons::ring(
                self.dc,
                [35, 55, 102, 102].map(|p| self.p(p)),
                self.p(10),
                self.line,
                segments,
            );
            self.text(
                [30, 86, 112, 40],
                &if matches!(m, Cpu | Gpu) {
                    percent(level.map(|n| (n * 10.).round() / 10.))
                } else {
                    value(Cpu, level, false)
                },
                4,
                self.ink,
                DT_CENTER,
            );
        };
        match m {
            Gpu => {
                ring(s.gpu, &[(s.gpu.unwrap_or_default(), blue)]);
                if v.scrub.is_some() {
                    self.stat(172, 68, "最忙引擎占用", &percent(s.gpu));
                    self.stat(
                        172,
                        110,
                        "采样时间",
                        &format!("{:02}:{:02}:{:02}", s.clock[0], s.clock[1], s.clock[2]),
                    );
                } else {
                    let g = &v.details.gpu;
                    let busy = g.engines.first().filter(|(_, n)| *n > 0.).map_or(
                        if s.gpu == Some(0.) { "空闲" } else { "—" },
                        |(n, _)| n.as_str(),
                    );
                    self.stat(172, 53, "最忙引擎", busy);
                    self.stat(
                        172,
                        89,
                        "专用 GPU 内存",
                        &or_dash(g.dedicated, details::size),
                    );
                    self.stat(172, 125, "共享 GPU 内存", &or_dash(g.shared, details::size));
                }
            }
            Cpu => {
                let kernel = s.kernel.unwrap_or_default();
                ring(
                    s.cpu,
                    &[
                        (kernel, red),
                        ((s.cpu.unwrap_or_default() - kernel).max(0.), blue),
                    ],
                );
                let accent = self.accent(Temperature);
                if s.temp.is_some() || v.scrub.is_some() {
                    self.stat(172, 53, "CPU 封装温度", &value(Temperature, s.temp, false));
                    if v.scrub.is_none() {
                        let (text, color) = if v.temperature_chart {
                            ("负载曲线", self.accent(Cpu))
                        } else {
                            ("温度曲线", accent)
                        };
                        self.pill([248, 56, 70, 24], 7, self.soft(color));
                        self.text([248, 56, 70, 24], text, 0, color, DT_CENTER);
                    }
                } else if matches!(
                    v.thermal,
                    crate::thermal::Status::Connecting | crate::thermal::Status::Live
                ) {
                    self.stat(172, 53, "CPU 封装温度", "等待读数…");
                } else {
                    self.pill(TEMP_BOX, 7, self.soft(accent));
                    let (title, tip) = match v.thermal {
                        crate::thermal::Status::Missing if !cfg!(feature = "store") => {
                            ("安装温度服务", "首次需管理员确认")
                        }
                        crate::thermal::Status::NoSensor => {
                            ("无封装温度读数", "检查驱动后点击重试")
                        }
                        _ => ("温度服务未连接", "点击重新连接"),
                    };
                    self.text([174, 51, 140, 19], title, 1, accent, DT_LEFT);
                    self.text(
                        [174, 69, 140, 15],
                        tip,
                        0,
                        if self.dark { self.dim } else { self.ink },
                        DT_LEFT,
                    );
                }
                self.stat(
                    172,
                    89,
                    "系统报告频率",
                    &or_dash(s.mhz, |v| format!("{:.2} GHz", v as f64 / 1000.)),
                );
                let t = s.uptime / 60;
                self.stat(
                    172,
                    125,
                    "开机时长",
                    &format!("{} 天 {} 时 {} 分", t / 1440, (t / 60) % 24, t % 60),
                );
            }
            Memory => {
                let [free, total] = s.memory_gib;
                let used = total - free;
                let nonpaged = s.performance.map_or(0., |p| p.nonpaged / 1073741824.);
                let pct = if total > 0. {
                    100. * nonpaged / total
                } else {
                    0.
                };
                ring(
                    s.ram,
                    &[
                        ((s.ram.unwrap_or_default() - pct).max(0.), blue),
                        (pct, ORANGE),
                    ],
                );
                self.stat(
                    172,
                    53,
                    "已用物理内存",
                    &or_dash(s.ram, |_| format!("{used:.2} GiB")),
                );
                self.stat(
                    172,
                    89,
                    "可用物理内存",
                    &or_dash(s.ram, |_| format!("{free:.2} GiB")),
                );
                self.stat(
                    172,
                    125,
                    "系统已提交",
                    &or_dash(s.performance, |p| details::size(p.commit)),
                );
            }
            Disk => {
                let pct = s.system_drive.map(|d| d.used_percent());
                ring(pct, &[(pct.unwrap_or_default(), blue)]);
                self.stat(
                    171,
                    38,
                    "系统盘可用",
                    &or_dash(s.system_drive, |d| details::size(d.free as f64)),
                );
                self.stat(
                    171,
                    71,
                    "系统盘已用",
                    &or_dash(s.system_drive, |d| details::size((d.total - d.free) as f64)),
                );
                self.stat(171, 104, "写入 · 所有磁盘", &value(m, s.disk[1], false));
                self.stat(171, 137, "读取 · 所有磁盘", &value(m, s.disk[0], false));
            }
            Network => {
                for (y, arrow, label, color, n) in [
                    (49, Icon::Up, "上传", red, s.net[1]),
                    (107, Icon::Down, "下载", blue, s.net[0]),
                ] {
                    self.pill([18, y + 6, 29, 29], 8, self.soft(color));
                    self.icon(arrow, 23, y + 11, 19, color);
                    self.text([55, y, 130, 26], &value(m, n, false), 2, color, DT_LEFT);
                    self.text([55, y + 24, 104, 16], label, 1, self.dim, DT_LEFT);
                }
                let net = v.details.network.as_ref().filter(|_| v.scrub.is_none());
                self.stat(
                    190,
                    54,
                    if v.scrub.is_none() {
                        "互联网 · Windows"
                    } else {
                        "活动网络接口"
                    },
                    if v.scrub.is_none() {
                        net.map_or("读取中…", |n| n.status)
                    } else {
                        link(s)
                    },
                );
                self.stat(
                    190,
                    91,
                    if v.scrub.is_none() {
                        "已建立 TCP 连接"
                    } else {
                        "活动网卡数"
                    },
                    &if v.scrub.is_none() {
                        net.map_or_else(|| "—".to_owned(), |n| n.connections.clone())
                    } else {
                        or_dash(s.network_ok.then_some(s.link_count), |n| n.to_string())
                    },
                );
                self.stat(
                    190,
                    128,
                    "采样时间",
                    &format!("{:02}:{:02}:{:02}", s.clock[0], s.clock[1], s.clock[2]),
                );
            }
            Battery => {
                self.battery_gauge([30, 75, 120, 61], s.battery, true);
                self.text(
                    [169, 68, 147, 48],
                    &value(m, s.battery.percent, false),
                    3,
                    self.ink,
                    DT_CENTER,
                );
                self.text(
                    [169, 117, 147, 25],
                    power_state(s.battery),
                    1,
                    self.dim,
                    DT_CENTER,
                );
            }
            _ => {}
        }
    }
    fn classic_history(&self, v: &View, m: Metric, cursor: Option<usize>) {
        let (blue, red, green) = self.palette();
        let h = v.history;
        let y = CLASSIC_CHART_Y;
        let slots = h.slots();
        let x = |i: usize| 18 + ((slots - h.0.len() + i) * 300 / (slots - 1)) as i32;
        self.section(
            171,
            if m == Temperature {
                "封装温度历史"
            } else if cursor.is_some() {
                "历史回看"
            } else if m == Battery {
                "电量历史"
            } else if m.pair() {
                "速率历史"
            } else {
                "负载历史"
            },
        );
        if m == Battery {
            let w = (300 / slots as i32 - 1).clamp(2, 8);
            for (i, s) in h.0.iter().enumerate() {
                if let Some(pct) = s.battery.percent {
                    let height = (pct * 0.72).round() as i32;
                    let l = 18 + ((slots - h.0.len() + i) * 300 / slots) as i32;
                    self.pill([l, y, w, 72], 1, self.line);
                    self.pill(
                        [l, y + 72 - height, w, height],
                        1,
                        if pct <= 15. { red } else { green },
                    );
                }
            }
        } else {
            if m.pair() {
                self.fill([18, y + 36, 300, 1], self.line);
            }
            for j in 0..if m.pair() { 2 } else { 1 } {
                let series: Vec<_> = h.0.iter().map(|s| s.values(m)[j]).collect();
                let peak = series.iter().flatten().copied().reduce(f64::max);
                let (top, height, scale) = if m.pair() {
                    let label = format!(
                        "{}峰值  {}",
                        match (m, j) {
                            (Disk, 1) => "写入",
                            (Disk, _) => "读取",
                            (_, 1) => "上传",
                            _ => "下载",
                        },
                        value(m, peak, false)
                    );
                    self.text(
                        [18, if j == 1 { y - 3 } else { y + 58 }, 135, 16],
                        &label,
                        0,
                        if j == 1 { red } else { blue },
                        DT_LEFT,
                    );
                    (
                        if j == 1 { y + 10 } else { y + 62 },
                        if j == 1 { 26 } else { -26 },
                        peak.unwrap_or_default().max(1.) * 1.08,
                    )
                } else if m == Temperature {
                    if let Some(stats) = temp_stats(h) {
                        self.text([18, y - 3, 300, 16], &stats, 0, self.dim, DT_CENTER);
                    }
                    (y + 16, 56, peak.unwrap_or(0.).max(100.).ceil())
                } else {
                    (
                        y,
                        72,
                        if m == Memory {
                            100.
                        } else {
                            (peak.unwrap_or_default() / 10.).ceil().clamp(1., 10.) * 10.
                        },
                    )
                };
                self.line_chart(
                    [18, top, 300, height],
                    &series,
                    slots,
                    scale,
                    if m == Temperature {
                        self.accent(Temperature)
                    } else if j == 1 {
                        red
                    } else {
                        blue
                    },
                    cursor,
                );
            }
        }
        if let Some(i) = cursor {
            let pad = if m == Temperature { 16 } else { 0 };
            self.fill([x(i), y + pad, 1, 72 - pad], self.dim);
        }
        let fmt = |s: &Sample| format!("{:02}:{:02}:{:02}", s.clock[0], s.clock[1], s.clock[2]);
        if let Some(s) = h.0.front() {
            self.text([18, y + 73, 86, 16], &fmt(s), 0, self.dim, DT_LEFT);
        }
        self.text(
            [232, y + 73, 86, 16],
            &fmt(&h.latest()),
            0,
            self.dim,
            DT_RIGHT,
        );
        let caption = if let Some(i) = cursor {
            fmt(&h.0[i])
        } else {
            format!("最近 {} 次", h.0.len())
        };
        self.text([104, y + 73, 128, 16], &caption, 0, self.dim, DT_CENTER);
    }
    fn live_rows(&self, v: &View, m: Metric, y: i32, caption: &str) {
        self.section(y, caption);
        if v.scrub.is_some() || v.details.metric != Some(m) || v.details.rows.is_empty() {
            self.text(
                [18, y + 35, 300, 23],
                if v.scrub.is_some() {
                    "移出图表可查看当前明细"
                } else {
                    "正在读取…"
                },
                1,
                self.dim,
                DT_CENTER,
            );
            return;
        }
        for (i, (name, val)) in v
            .details
            .rows
            .iter()
            .take(if m == Disk { 3 } else { 5 })
            .enumerate()
        {
            let y = y + 25 + i as i32 * 23;
            let w = if m == Disk { 60 } else { 194 };
            self.text(
                [19, y, w, 21],
                name,
                if name.is_ascii() { 8 } else { 1 },
                self.ink,
                DT_LEFT,
            );
            self.text([20 + w, y, 297 - w, 21], val, 1, self.ink, DT_RIGHT);
        }
    }
    fn readings(&self, v: &View, y: i32, rows: &[(String, String)], missing: &str) {
        if v.scrub.is_some() || rows.is_empty() {
            let label = if v.scrub.is_some() {
                "移出图表可查看当前数据"
            } else if v.details.metric != v.selected {
                "正在读取…"
            } else {
                missing
            };
            self.text([18, y, 300, 23], label, 1, self.dim, DT_CENTER);
            return;
        }
        for (i, (key, val)) in rows.iter().enumerate() {
            let top = y + i as i32 * 23;
            let split = if key.starts_with("磁盘 ") {
                76
            } else if key.contains("状态") || key.contains("累计") {
                104
            } else {
                126
            };
            let color = if val.contains("警告") && !val.contains("无警告") {
                ORANGE
            } else {
                self.ink
            };
            self.text([19, top, split - 22, 22], key, 1, self.ink, DT_LEFT);
            self.text(
                [split, top, 317 - split, 22],
                address_value(v.addresses, key, val),
                1,
                color,
                DT_RIGHT,
            );
        }
    }
    fn gateway_quality(&self, v: &View) {
        if v.scrub.is_some() {
            self.text(
                [18, 490, 300, 28],
                "移出图表可测试本地网关",
                1,
                self.dim,
                DT_CENTER,
            );
            return;
        }
        let g = v.gateway;
        let accent = if g.running {
            self.accent(Temperature)
        } else {
            self.accent(Cpu)
        };
        self.pill(GATEWAY_BUTTON, 7, self.soft(accent));
        self.text(GATEWAY_BUTTON, &g.action(), 0, accent, DT_CENTER);
        self.text([19, 480, 210, 24], "局域网质量", 1, self.ink, DT_LEFT);
        if let Some(error) = g.error {
            self.text([19, 509, 298, 24], error, 0, self.dim, DT_LEFT);
        } else if g.sent == 0 {
            self.text(
                [19, 509, 298, 24],
                if g.running {
                    "正在检测本地网关…"
                } else {
                    "仅测试本地网关 · 每秒 1 次，共 10 次"
                },
                0,
                self.dim,
                DT_LEFT,
            );
        } else {
            let ms = |value| or_dash(value, |v: f64| format!("{v:.1} ms"));
            let mean = if g.average() == Some(0.) {
                "<1 ms".into()
            } else {
                ms(g.average())
            };
            for (x, label, reading) in [
                (18, "平均延迟", mean),
                (118, "抖动", ms(g.jitter())),
                (218, "未响应", format!("{} / {}", g.missing(), g.sent)),
            ] {
                self.text([x, 507, 100, 16], label, 0, self.dim, DT_CENTER);
                self.text([x, 523, 100, 21], &reading, 1, self.ink, DT_CENTER);
            }
        }
    }
    pub(super) fn classic_panel(&self, v: &View, m: Metric) {
        let cursor = v.scrub.and_then(|p| v.history.index_at(p, 300));
        let s = cursor.map_or_else(|| v.history.latest(), |i| v.history.0[i]);
        let (blue, red, green) = self.palette();
        self.icon(Icon::Metric(m), 17, 13, 18, self.dim);
        let title = match m {
            Cpu => "CPU",
            Gpu => "GPU",
            Memory => "内存",
            Disk => "磁盘",
            _ => m.name(),
        };
        self.text([70, 7, 196, 29], title, 2, self.ink, DT_CENTER);
        if v.pinned {
            self.pill([266, 9, 26, 26], 8, self.soft(blue));
        }
        self.icon(
            Icon::Pin,
            270,
            13,
            18,
            if v.pinned { blue } else { self.dim },
        );
        self.icon(Icon::Close, 299, 12, 20, self.dim);
        self.summary(v, m, &s);
        let chart = if m == Cpu && v.temperature_chart && v.history.latest().temp.is_some() {
            Temperature
        } else {
            m
        };
        self.classic_history(v, chart, cursor);
        let snapshot_time = s.performance.filter(|p| p.clock != s.clock).map(|p| {
            let [h, m, sec] = p.clock;
            format!("{h:02}:{m:02}:{sec:02}")
        });
        match m {
            Gpu => {
                self.section(296, "各类引擎 · 最高占用");
                let engines = &v.details.gpu.engines;
                if v.scrub.is_some() || engines.is_empty() {
                    let label = if v.scrub.is_some() {
                        "移出图表可查看当前引擎"
                    } else if v.details.metric != Some(Gpu) {
                        "正在读取…"
                    } else {
                        "暂无引擎数据"
                    };
                    self.text([18, 362, 300, 28], label, 1, self.dim, DT_CENTER);
                } else {
                    for (i, (name, n)) in engines.iter().enumerate() {
                        let y = 322 + i as i32 * 25;
                        let w = (145. * n / 100.).round() as i32;
                        self.text([18, y, 86, 22], name, 1, self.ink, DT_LEFT);
                        self.pill([108, y + 8, 145, 7], 3, self.line);
                        if *n > 0. {
                            self.pill(
                                [108, y + 8, w.max(2), 7],
                                3,
                                if i == 0 { blue } else { 0x16bfcb },
                            );
                        }
                        self.text([255, y, 62, 22], &percent(Some(*n)), 1, self.ink, DT_RIGHT);
                    }
                }
                let title = "高占用进程 · GPU";
                if v.scrub.is_none() && v.details.metric == Some(Gpu) && v.details.rows.is_empty() {
                    self.section(454, title);
                    self.text(
                        [18, 490, 300, 23],
                        if s.gpu.is_some() {
                            "当前无活跃 GPU 进程"
                        } else {
                            "暂无进程数据"
                        },
                        1,
                        self.dim,
                        DT_CENTER,
                    );
                } else {
                    self.live_rows(v, m, 454, title);
                }
            }
            Cpu => {
                let n = s.core_count as i32;
                for i in 0..n {
                    let a = 18 + i * 300 / n;
                    let w = 18 + (i + 1) * 300 / n - a - 2;
                    let h = (s.cores[i as usize] as i32 * 36 + 50) / 100;
                    self.pill([a, 293, w, 36], 3, self.line);
                    if h > 0 {
                        self.pill([a, 329 - h, w, h], 2, 0x16bfcb);
                    }
                }
                self.section(335, "详细信息");
                let [system, user, idle] = cpu_parts(&s);
                self.item(360, red, "系统", &percent(system));
                self.item(383, blue, "用户", &percent(user));
                self.item(406, self.dim, "空闲", &percent(idle));
                let caption = snapshot_time
                    .as_ref()
                    .map(|time| format!("进程 / 线程 · {time}"));
                self.item(
                    429,
                    0,
                    caption.as_deref().unwrap_or("进程 / 线程"),
                    &or_dash(s.performance, |p| {
                        format!("{} / {}", p.processes, p.threads)
                    }),
                );
                self.readings(v, 452, &v.details.extra, "暂无核心分组数据");
                let top = 509 + 23 * v.details.extra.len().saturating_sub(2) as i32;
                self.section(top, "平均占用");
                for (i, minutes) in [1, 5, 15].iter().enumerate() {
                    let x = 18 + i as i32 * 100;
                    let label = if i == 0 && s.cpu_span_sec < 60 {
                        if s.cpu_span_sec == 0 {
                            "采样中".to_owned()
                        } else {
                            format!("{} 秒", s.cpu_span_sec)
                        }
                    } else {
                        format!("{minutes} 分钟")
                    };
                    self.text([x, top + 23, 100, 17], &label, 0, self.dim, DT_CENTER);
                    self.text(
                        [x, top + 39, 100, 24],
                        &percent(s.cpu_means[i]),
                        2,
                        self.ink,
                        DT_CENTER,
                    );
                }
                self.live_rows(v, m, top + 72, "高占用进程 · CPU");
            }
            Memory => {
                let caption = snapshot_time
                    .as_ref()
                    .map(|time| format!("系统明细 · {time}"));
                self.section(293, caption.as_deref().unwrap_or("详细信息"));
                let p = s.performance;
                self.item(
                    317,
                    0,
                    "物理内存总量",
                    &or_dash(s.ram, |_| format!("{:.2} GiB", s.memory_gib[1])),
                );
                self.item(
                    340,
                    ORANGE,
                    "非分页池",
                    &or_dash(p, |p| details::size(p.nonpaged)),
                );
                self.item(363, 0, "系统缓存", &or_dash(p, |p| details::size(p.cache)));
                self.item(386, 0, "提交上限", &or_dash(p, |p| details::size(p.limit)));
                self.item(409, 0, "内核内存", &or_dash(p, |p| details::size(p.kernel)));
                self.item(
                    432,
                    0,
                    "提交占比",
                    &or_dash(p.filter(|p| p.limit > 0.), |p| {
                        format!("{:.1}%", 100. * p.commit / p.limit)
                    }),
                );
                self.readings(v, 455, &v.details.extra, "暂无分页文件读数");
                self.live_rows(v, m, 535, "高占用进程 · 专用工作集");
            }
            Disk => {
                self.section(295, "详细信息");
                self.item(
                    320,
                    blue,
                    "系统盘",
                    &or_dash(s.system_drive, |d| {
                        format!("{}:   {}", d.letter, details::size(d.total as f64))
                    }),
                );
                self.item(
                    344,
                    0,
                    "物理盘读写合计",
                    &value(m, s.disk[0].zip(s.disk[1]).map(|(r, w)| r + w), false),
                );
                self.live_rows(v, m, 375, "固定磁盘 · 可用 / 总量");
                self.section(477, "物理磁盘");
                self.readings(v, 502, &v.details.extra, "设备未提供健康信息");
                let top = 650 + 23 * v.details.extra.len().saturating_sub(6) as i32;
                self.section(top, "进程 I/O · 含文件与设备");
                if v.scrub.is_none() {
                    if v.details.io.is_empty() {
                        self.text(
                            [18, top + 30, 300, 22],
                            "暂无进程 I/O 速率",
                            1,
                            self.dim,
                            DT_CENTER,
                        );
                    }
                    for (i, (key, val)) in v.details.io.iter().enumerate() {
                        let y = top + 25 + i as i32 * 23;
                        self.text([19, y, 184, 21], key, 1, self.ink, DT_LEFT);
                        self.text([208, y, 109, 21], val, 1, self.ink, DT_RIGHT);
                    }
                }
            }
            Network => {
                self.section(296, "网卡连接历史");
                for (i, point) in v.history.0.iter().enumerate() {
                    let j = 60 - v.history.0.len() + i;
                    let color = if !point.network_ok {
                        self.line
                    } else if point.link_count > 0 {
                        green
                    } else {
                        red
                    };
                    self.pill(
                        [19 + (j % 30) as i32 * 10, 323 + (j / 30) as i32 * 11, 8, 9],
                        1,
                        color,
                    );
                }
                self.section(358, "本次运行");
                self.item(383, red, "总上传", &details::size(s.traffic[1]));
                self.item(407, blue, "总下载", &details::size(s.traffic[0]));
                self.item(431, 0, "连接类型", link(&s));
                self.item(
                    455,
                    0,
                    "网卡状态",
                    if !s.network_ok {
                        "未知"
                    } else if s.link_count == 0 {
                        "未连接"
                    } else {
                        "已连接"
                    },
                );
                self.gateway_quality(v);
                let label = if v.details.network.as_ref().is_some_and(|n| n.partial) {
                    "进程 TCP 连接 · 部分可用"
                } else {
                    "进程 TCP 连接 · 不含回环"
                };
                if let Some(r) = v
                    .details
                    .network
                    .as_ref()
                    .and_then(|n| n.speeds.as_ref())
                    .filter(|_| v.scrub.is_none())
                {
                    self.section(
                        550,
                        if r.partial {
                            "进程网速 · 部分数据"
                        } else {
                            "进程网速 · TCP + UDP"
                        },
                    );
                    self.text([19, 570, 134, 17], "进程", 0, self.dim, DT_LEFT);
                    self.text([155, 570, 78, 17], "↓ 下载", 0, blue, DT_RIGHT);
                    self.text([239, 570, 78, 17], "↑ 上传", 0, red, DT_RIGHT);
                    if r.rows.is_empty() {
                        self.text(
                            [18, 606, 300, 24],
                            "当前会话暂无流量",
                            1,
                            self.dim,
                            DT_CENTER,
                        );
                    }
                    for (i, (name, rates)) in r.rows.iter().enumerate() {
                        let y = 589 + 22 * i as i32;
                        self.text(
                            [19, y, 134, 21],
                            name,
                            if name.is_ascii() { 8 } else { 1 },
                            self.ink,
                            DT_LEFT,
                        );
                        for (j, &rate) in rates.iter().enumerate() {
                            self.text(
                                [155 + 84 * j as i32, y, 78, 21],
                                &value(m, Some(rate), false),
                                1,
                                self.ink,
                                DT_RIGHT,
                            );
                        }
                    }
                } else if v.scrub.is_none()
                    && v.details.network.is_some()
                    && v.details.rows.is_empty()
                {
                    self.section(550, label);
                    self.text([18, 590, 300, 24], "暂无可用连接", 1, self.dim, DT_CENTER);
                } else {
                    self.live_rows(v, m, 550, label);
                }
                self.section(708, "接口信息");
                if v.scrub.is_none() && !v.details.extra.is_empty() {
                    let accent = self.accent(Cpu);
                    self.pill(ADDRESSES_BUTTON, 7, self.soft(accent));
                    self.text(
                        ADDRESSES_BUTTON,
                        if v.addresses {
                            "隐藏地址"
                        } else {
                            "显示地址"
                        },
                        0,
                        accent,
                        DT_CENTER,
                    );
                }
                self.readings(v, 737, &v.details.extra, "没有可用的物理网卡");
            }
            Battery => {
                let p = s.battery;
                self.section(298, "电源信息");
                self.item(
                    325,
                    0,
                    "电源",
                    &or_dash(p.ac, |b| {
                        if b {
                            "交流电".into()
                        } else {
                            "电池".into()
                        }
                    }),
                );
                self.item(
                    350,
                    0,
                    "节电模式",
                    &or_dash(p.saver, |b| {
                        if b {
                            "已开启".into()
                        } else {
                            "已关闭".into()
                        }
                    }),
                );
                self.item(
                    375,
                    green,
                    "剩余容量",
                    &or_dash(p.capacity, |a| format!("{:.2} Wh", a[0] as f64 / 1000.)),
                );
                self.item(
                    400,
                    0,
                    "满充容量",
                    &or_dash(p.capacity, |a| format!("{:.2} Wh", a[1] as f64 / 1000.)),
                );
                self.item(
                    425,
                    0,
                    "充放电功率",
                    &or_dash(p.watts, |w| format!("{w:.2} W")),
                );
                self.item(
                    450,
                    0,
                    if p.ac == Some(true) {
                        "预计充满时间"
                    } else {
                        "预计可用时间"
                    },
                    &duration_label(p),
                );
                self.section(481, "电池详情");
                self.readings(v, 506, &v.details.extra, "设备未提供电池详情");
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gpu_details_are_available_in_all_layouts() {
        for style in [
            Style::Mini,
            Style::Compact,
            Style::Graph,
            Style::Strip,
            Style::Stack,
            Style::Classic,
        ] {
            assert_eq!(classic_height(style, Gpu), Some(618));
        }
    }
    #[test]
    fn address_mask_only_affects_private_values() {
        assert!(addresses_hit(233, 710));
        assert!(!addresses_hit(233, 731));
        assert!(!gateway_hit(233, 710));
        for key in ["本机 IPv4", "物理地址"] {
            assert_eq!(address_value(false, key, "private"), "••••••");
            assert_eq!(address_value(true, key, "private"), "private");
        }
        assert_eq!(address_value(false, "实时 ↓ / ↑", "rate"), "rate");
    }
    #[test]
    fn temperature_chart_ignores_gaps() {
        let mut h = History::default();
        assert_eq!(temp_stats(&h), None);
        for temp in [Some(46.), None, Some(51.)] {
            h.push(Sample {
                temp,
                ..Default::default()
            });
        }
        assert_eq!(
            temp_stats(&h).unwrap(),
            "最低 46°C      平均 48.5°C      最高 51°C"
        );
        assert!(temperature_hit(270, 68));
        assert!(!temperature_hit(270, 90));
    }
    #[test]
    fn extra_disks_expand_the_scroll_area() {
        let mut details = Details::default();
        let height = classic_height(Style::Classic, Disk).unwrap();
        details.extra.resize(6, Default::default());
        assert_eq!(content_height(Style::Classic, Disk, &details), Some(height));
        details.extra.resize(9, Default::default());
        assert_eq!(
            content_height(Style::Classic, Disk, &details),
            Some(height + 69)
        );
        assert_eq!(content_height(Style::Stack, Disk, &details), None);
    }
    #[test]
    fn rounded_cpu_parts_keep_the_displayed_total() {
        let sample = Sample {
            cpu: Some(1.38),
            kernel: Some(0.74),
            ..Default::default()
        };
        assert_eq!(cpu_parts(&sample), [Some(0.7), Some(0.7), Some(98.6)]);
        assert_eq!(cpu_parts(&Sample::default()), [None; 3]);
    }
    #[test]
    fn ac_power_is_not_always_charging() {
        let mut p = Power {
            ac: Some(true),
            charging: Some(false),
            percent: Some(95.),
            ..Default::default()
        };
        assert_eq!(power_state(p), "已接电 · 未充电");
        assert_eq!(duration_label(p), "未充电");
        p.charging = Some(true);
        assert_eq!(power_state(p), "正在充电");
        assert_eq!(duration_label(p), "—");
        p.percent = Some(100.);
        assert_eq!(duration_label(p), "已充满");
    }
}
