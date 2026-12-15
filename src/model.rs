use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Metric {
    Cpu,
    Memory,
    Gpu,
    Temperature,
    Network,
    Disk,
    Battery,
}
use Metric::*;
pub const ALL: [Metric; 7] = [Cpu, Memory, Gpu, Temperature, Network, Disk, Battery];
pub const HISTORY: usize = 60;

impl Metric {
    pub fn name(self) -> &'static str {
        [
            tr("Processor", "处理器"),
            tr("Memory", "物理内存"),
            tr("Graphics", "图形处理器"),
            tr("CPU temp.", "CPU 温度"),
            tr("Network", "网络"),
            tr("Disk", "磁盘"),
            tr("Battery", "电池"),
        ][self as usize]
    }
    pub fn label(self) -> &'static str {
        ["CPU", "RAM", "GPU", "TEMP", "NET", "DISK", "BAT"][self as usize]
    }
    pub fn pair(self) -> bool {
        matches!(self, Network | Disk)
    }
    pub fn width(self, style: Style) -> i32 {
        let widths = match style {
            Style::Mini => [38, 38, 38, 44, 62, 50, 38],
            Style::Compact => [44, 44, 44, 50, 77, 65, 44],
            Style::Graph => [78, 78, 78, 54, 89, 76, 44],
            Style::Strip => [52, 52, 52, 56, 92, 58, 54],
            Style::Stack => [54, 54, 54, 58, 53, 54, 54],
            Style::Classic => [43, 43, 43, 52, 75, 43, 39],
        };
        widths[self as usize]
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Mini,
    Compact,
    Graph,
    Strip,
    #[default]
    Stack,
    Classic,
}
impl Style {
    pub fn height(self) -> i32 {
        match self {
            Self::Strip => 30,
            Self::Classic => 34,
            _ => 38,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dock {
    #[default]
    Left,
    Center,
    Start,
    Top,
    Free,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Appearance {
    order: Vec<Metric>,
    frame: bool,
    dividers: bool,
    auto_temperature: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub(crate) alternate: Option<Appearance>,
    pub theme: Theme,
    pub language: crate::i18n::Language,
    pub frame: bool,
    pub wallpaper_tint: bool,
    pub dividers: bool,
    pub row_dividers: bool,
    pub order: Vec<Metric>,
    pub style: Style,
    pub dock: Dock,
    pub mono: bool,
    pub position: Option<[i32; 2]>,
    pub glide: bool,
    // None means the user has not chosen yet, including pre-consent settings.
    pub enhanced_monitoring: Option<bool>,
    // A saved 0.5 layout without this field keeps the user's explicit item list.
    #[serde(default)]
    pub auto_temperature: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            alternate: None,
            order: vec![Cpu, Memory, Gpu, Network, Disk],
            style: Style::Stack,
            theme: Theme::System,
            language: Default::default(),
            wallpaper_tint: true,
            frame: true,
            dividers: true,
            row_dividers: true,
            dock: Dock::Left,
            mono: false,
            position: None,
            glide: true,
            enhanced_monitoring: None,
            auto_temperature: true,
        }
    }
}
impl Settings {
    pub fn remove_sensor_options(&mut self) {
        self.enhanced_monitoring = None;
        for order in
            std::iter::once(&mut self.order).chain(self.alternate.iter_mut().map(|a| &mut a.order))
        {
            order.retain(|&m| m != Temperature);
            if order.is_empty() {
                order.push(Cpu);
            }
        }
    }
    pub fn load(path: &Path) -> Self {
        let mut s: Self = fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for order in
            std::iter::once(&mut s.order).chain(s.alternate.iter_mut().map(|a| &mut a.order))
        {
            let mut seen = [false; ALL.len()];
            order.retain(|m| !std::mem::replace(&mut seen[*m as usize], true));
        }
        if s.order.is_empty() {
            s.order = Self::default().order;
        }
        s
    }
    pub fn choose_style(&mut self, style: Style, battery: bool) {
        if (style == Style::Classic) != (self.style == Style::Classic) {
            let mut other = self
                .alternate
                .take()
                .filter(|a| !a.order.is_empty())
                .unwrap_or_else(|| {
                    if style == Style::Classic {
                        let mut order = vec![Cpu, Memory, Disk, Network];
                        if battery {
                            order.push(Battery);
                        }
                        Appearance {
                            order,
                            frame: false,
                            dividers: false,
                            auto_temperature: false,
                        }
                    } else {
                        Appearance {
                            order: Self::default().order,
                            frame: true,
                            dividers: true,
                            auto_temperature: true,
                        }
                    }
                });
            std::mem::swap(&mut self.order, &mut other.order);
            std::mem::swap(&mut self.frame, &mut other.frame);
            std::mem::swap(&mut self.dividers, &mut other.dividers);
            std::mem::swap(&mut self.auto_temperature, &mut other.auto_temperature);
            self.alternate = Some(other);
        }
        self.style = style;
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }
    pub fn toggle(&mut self, m: Metric) {
        if m == Temperature {
            self.auto_temperature = false;
        }
        if !self.order.contains(&m) {
            self.order.push(m)
        } else if self.order.len() > 1 {
            self.order.retain(|&item| item != m)
        }
    }
    pub fn sync_temperature(&mut self, available: bool) {
        if !self.auto_temperature {
            return;
        }
        if available && !self.order.contains(&Temperature) {
            let i = self
                .order
                .iter()
                .position(|m| m.pair())
                .unwrap_or(self.order.len());
            self.order.insert(i, Temperature);
        } else if !available && self.order.len() > 1 {
            self.order.retain(|&m| m != Temperature);
        }
    }
}
pub fn data_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(
        if cfg!(feature = "store") {
            "PulseMetrics"
        } else {
            "PulseRust"
        },
    )
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

// Preserve menu order down each column. Bidirectional rates use both rows.
fn arrange(order: &[Metric], style: Style) -> (i32, Vec<Cell>) {
    let mut cells = Vec::with_capacity(order.len());
    let mut x = 0;
    while cells.len() < order.len() {
        let i = cells.len();
        let m = order[i];
        let mut width = m.width(style);
        let height = style.height();
        if style == Style::Stack && !m.pair() && order.get(i + 1).is_some_and(|n| !n.pair()) {
            width = width.max(order[i + 1].width(style));
            for y in [0, height / 2] {
                cells.push(Cell {
                    x,
                    y,
                    width,
                    height: height / 2,
                });
            }
        } else {
            cells.push(Cell {
                x,
                y: 0,
                width,
                height,
            });
        }
        x += width;
    }
    (x, cells)
}

#[derive(Debug, PartialEq)]
pub struct Layout {
    pub style: Style,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Cell>,
    pub floating: bool,
}
impl Layout {
    pub fn new(s: &Settings, available: i32, screen: i32, taskbar_y: i32, taskbar_h: i32) -> Self {
        let mut style = s.style;
        let (mut width, mut cells) = arrange(&s.order, style);
        let pad_x = if s.frame { 6 } else { 0 };
        let pad_y = |st: Style, floating: bool| {
            if s.frame && (floating || st.height() + 4 <= taskbar_h) {
                2
            } else {
                0
            }
        };
        let mut floating = matches!(s.dock, Dock::Top | Dock::Free);
        let fits = |st: Style, w: i32| st.height() <= taskbar_h && w + 2 * pad_x + 16 <= available;
        if !floating && !fits(style, width) {
            floating = true;
            for candidate in [Style::Stack, Style::Mini, Style::Strip] {
                if candidate == s.style || candidate.height() > taskbar_h {
                    continue;
                }
                let (w, next) = arrange(&s.order, candidate);
                if fits(candidate, w) {
                    style = candidate;
                    width = w;
                    cells = next;
                    floating = false;
                    break;
                }
            }
        }
        let pad_y = pad_y(style, floating);
        width += 2 * pad_x;
        let height = style.height() + 2 * pad_y;
        for cell in &mut cells {
            cell.x += pad_x;
            cell.y += pad_y;
        }
        let x = if floating {
            (screen - width) / 2
        } else {
            match s.dock {
                Dock::Start => available - width - 8,
                Dock::Center => (available - width) / 2,
                _ => 8,
            }
        };
        let (x, y) = match (s.dock, s.position) {
            (Dock::Free, Some([left, top])) => (
                left.clamp(0, (screen - width).max(0)),
                top.clamp(0, (taskbar_y - height).max(0)),
            ),
            _ => (
                x.max(0),
                if floating {
                    6
                } else {
                    taskbar_y + (taskbar_h - height) / 2
                },
            ),
        };
        Self {
            style,
            x,
            y,
            width,
            height,
            cells,
            floating,
        }
    }
    // Stacked items share an x coordinate. Only a change of column needs a rule.
    pub fn column_boundaries(&self) -> impl Iterator<Item = i32> + '_ {
        self.cells
            .windows(2)
            .filter_map(|pair| (pair[0].x != pair[1].x).then_some(pair[1].x))
    }
    // Two separate metrics share a column. A rate pair or a trend uses one cell.
    pub fn split_columns(&self) -> impl Iterator<Item = &Cell> {
        self.cells
            .windows(2)
            .filter_map(|pair| (pair[0].x == pair[1].x).then_some(&pair[0]))
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        // Make the inner padding part of the nearest item's click target.
        let first = self.cells.first()?;
        let x = x.clamp(first.x, self.width - first.x - 1);
        let y = y.clamp(first.y, self.height - first.y - 1);
        self.cells
            .iter()
            .position(|c| (c.x..c.x + c.width).contains(&x) && (c.y..c.y + c.height).contains(&y))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub clock: [u16; 3],
    pub cores: [u8; 32],
    pub core_count: usize,
    pub core_mhz: [u32; 32],
    pub cpu: Option<f64>,
    pub cpu_means: [Option<f64>; 3],
    pub cpu_span_sec: u16,
    pub ram: Option<f64>,
    pub gpu: Option<f64>,
    pub temp: Option<f64>,
    pub net: [Option<f64>; 2],
    pub traffic: [f64; 2],
    pub disk: [Option<f64>; 2],
    pub memory_gib: [f64; 2],
    pub link_count: usize,
    pub network_ok: bool,
    pub wifi: bool,
    pub wired: bool,
    pub uptime: u64,
    pub kernel: Option<f64>,
    pub mhz: Option<u32>,
    pub performance: Option<Performance>,
    pub system_drive: Option<Drive>,
    pub battery: Power,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Power {
    pub percent: Option<f64>,
    pub ac: Option<bool>,
    pub charging: Option<bool>,
    pub saver: Option<bool>,
    pub remaining_min: Option<u32>,
    pub capacity: Option<[u32; 2]>,
    pub watts: Option<f64>,
}
impl Power {
    /// Linear estimate at the current net charge rate. The firmware may taper it.
    pub fn minutes_to_full(self) -> Option<u32> {
        if self.ac != Some(true) || self.charging != Some(true) || self.percent == Some(100.) {
            return None;
        }
        let [now, full] = self.capacity?;
        let watts = self.watts?;
        if now >= full || !watts.is_finite() || watts <= 0. {
            return None;
        }
        let minutes = (f64::from(full - now) * 0.06 / watts).ceil();
        (minutes <= 1440.).then_some(minutes as u32)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Performance {
    pub clock: [u16; 3],
    pub commit: f64,
    pub limit: f64,
    pub cache: f64,
    pub nonpaged: f64,
    pub kernel: f64,
    pub processes: u32,
    pub threads: u32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Drive {
    pub letter: char,
    pub free: u64,
    pub total: u64,
}
impl Drive {
    pub fn used_percent(self) -> f64 {
        100. * (1. - self.free as f64 / self.total as f64)
    }
}
impl Sample {
    pub fn values(&self, m: Metric) -> [Option<f64>; 2] {
        let v = match m {
            Cpu => self.cpu,
            Memory => self.ram,
            Gpu => self.gpu,
            Temperature => self.temp,
            Network => return self.net,
            Disk => return self.disk,
            Battery => self.battery.percent,
        };
        [v, None]
    }
}
#[derive(Clone, Default)]
pub struct History(pub VecDeque<Sample>);
impl History {
    pub fn push(&mut self, s: Sample) {
        if self.0.len() >= HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(s);
    }
    pub fn latest(&self) -> Sample {
        self.0.back().copied().unwrap_or_default()
    }
    pub fn slots(&self) -> usize {
        self.0.len().max(12)
    }
    pub fn index_at(&self, x: i32, width: i32) -> Option<usize> {
        let n = self.0.len();
        if n == 0 || width <= 0 || !(0..=width).contains(&x) {
            return None;
        }
        let slot = (x as usize * (self.slots() - 1) + width as usize / 2) / width as usize;
        slot.checked_sub(self.slots() - n)
    }
}
/// Scrolling live data continues while the user inspects a fixed chart.
#[derive(Default)]
pub struct Inspection {
    frozen: Option<History>,
    pub x: Option<i32>,
}
impl Inspection {
    pub fn hover(&mut self, live: &History, x: Option<i32>) -> bool {
        let x = x.filter(|&p| self.data(live).index_at(p, 300).is_some());
        if self.x == x {
            return false;
        }
        self.x = x;
        if x.is_none() {
            self.frozen = None;
        } else if self.frozen.is_none() {
            self.frozen = Some(live.clone());
        }
        true
    }
    pub fn data<'a>(&'a self, live: &'a History) -> &'a History {
        self.frozen.as_ref().unwrap_or(live)
    }
}
pub fn value(m: Metric, n: Option<f64>, short: bool) -> String {
    let Some(mut v) = n.filter(|x| x.is_finite() && *x >= 0.0) else {
        return "—".into();
    };
    if m == Temperature {
        return format!("{v:.0}°C");
    }
    if !m.pair() {
        return format!("{v:.0}%");
    }
    let units = if short {
        ["B", "K", "M", "G", "T"]
    } else {
        ["B/s", "KB/s", "MB/s", "GB/s", "TB/s"]
    };
    let mut i = 0;
    while v >= 999.5 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i > 0 && v < 9.95 {
        format!("{v:.1}{}", units[i])
    } else {
        format!("{v:.0}{}", units[i])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspecting_keeps_selected_sample_while_live_data_advances() {
        let mut h = History::default();
        let mut focus = Inspection::default();
        h.push(Sample {
            cpu: Some(1.),
            ..Default::default()
        });
        assert!(!focus.hover(&h, Some(0)));
        assert!(focus.hover(&h, Some(300)));
        for _ in 0..70 {
            h.push(Sample {
                cpu: Some(20.),
                ..Default::default()
            });
        }
        assert_eq!(focus.data(&h).latest().cpu, Some(1.));
        assert!(focus.hover(&h, None));
        assert_eq!(focus.data(&h).latest().cpu, Some(20.));
    }
    #[test]
    fn cursor_respects_empty_history() {
        let mut h = History::default();
        assert_eq!(h.index_at(300, 300), None);
        for _ in 0..3 {
            h.push(Sample::default());
        }
        assert_eq!(h.index_at(0, 300), None);
        assert_eq!(h.index_at(245, 300), Some(0));
        assert_eq!(h.index_at(300, 300), Some(2));
        assert_eq!(h.index_at(301, 300), None);
    }
    #[test]
    fn drag_clamped_on_resize() {
        let s = Settings {
            dock: Dock::Free,
            position: Some([1600, 1000]),
            ..Default::default()
        };
        let l = Layout::new(&s, 0, 1280, 720, 48);
        assert_eq!(l.x + l.width, 1280);
        assert_eq!(l.y, 678);
        assert!(l.floating);
    }
    #[test]
    fn old_settings_keep_defaults() {
        let s: Settings = serde_json::from_str(r#"{"style":"Mini","mono":true}"#).unwrap();
        assert!(s.glide && s.mono && s.frame && s.dividers && s.row_dividers && s.wallpaper_tint);
        assert!(!s.auto_temperature);
        assert_eq!(s.position, None);
    }
    #[test]
    fn monitoring_requires_consent_independent_of_column_visibility() {
        let mut settings: Settings = serde_json::from_str(r#"{"auto_temperature":true}"#).unwrap();
        assert_eq!(settings.enhanced_monitoring, None);
        for enabled in [false, true] {
            settings.enhanced_monitoring = Some(enabled);
            settings.choose_style(Style::Classic, false);
            settings.toggle(Temperature);
            settings = serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
            assert_eq!(settings.enhanced_monitoring, Some(enabled));
        }
        settings.order = vec![Temperature];
        settings.alternate.as_mut().unwrap().order = vec![Temperature, Network];
        settings.remove_sensor_options();
        assert_eq!(settings.order, [Cpu]);
        assert_eq!(settings.enhanced_monitoring, None);
        settings.choose_style(Style::Stack, false);
        assert_eq!(settings.order, [Network]);
    }
    #[test]
    fn strip_fits_and_centers() {
        let mut s = Settings {
            style: Style::Strip,
            frame: false,
            ..Default::default()
        };
        s.order.insert(3, Metric::Temperature);
        let l = Layout::new(&s, 520, 1707, 1019, 48);
        assert_eq!((l.width, l.y, l.style.height()), (362, 1028, 30));
        assert_eq!(Layout::new(&s, 300, 1707, 1019, 48).style, Style::Stack);
    }
    #[test]
    fn temperature_can_follow_the_helper_without_overriding_manual_selection() {
        let mut s = Settings::default();
        s.sync_temperature(true);
        s.sync_temperature(true);
        assert_eq!(s.order, ALL[..6]);
        s.sync_temperature(false);
        assert_eq!(s.order, Settings::default().order);
        s.toggle(Temperature);
        s.sync_temperature(false);
        assert!(s.order.contains(&Temperature));
        s.toggle(Temperature);
        s.sync_temperature(true);
        assert!(!s.order.contains(&Temperature));
        s.order = vec![Temperature];
        s.auto_temperature = true;
        s.sync_temperature(false);
        assert_eq!(s.order, [Temperature]);
    }
    #[test]
    fn stacked_columns_preserve_order_and_hit_areas() {
        let s = Settings {
            order: ALL[..6].to_vec(),
            frame: false,
            ..Default::default()
        };
        let l = Layout::new(&s, 520, 1707, 1019, 48);
        assert_eq!((l.width, l.style.height()), (219, 38));
        assert_eq!(l.hit(4, 18), Some(0));
        assert_eq!(l.hit(4, 19), Some(1));
        assert_eq!(l.hit(54, 19), Some(3));
        assert_eq!(l.hit(112, 19), Some(4));
        assert_eq!(Layout::new(&s, 520, 1707, 1019, 32).style, Style::Strip);
        assert_eq!(Layout::new(&s, 520, 1707, 1019, 48).style, Style::Stack);
    }
    #[test]
    fn classic_profile_restores_custom_order_and_appearance() {
        let mut s = Settings {
            order: vec![Gpu, Cpu, Network],
            ..Default::default()
        };
        s.choose_style(Style::Classic, true);
        s.sync_temperature(true);
        assert_eq!(s.order, [Cpu, Memory, Disk, Network, Battery]);
        assert!(!s.frame && !s.dividers);
        s.toggle(Network);
        let mut s: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        s.choose_style(Style::Stack, true);
        assert!(s.auto_temperature);
        assert_eq!(s.order, [Gpu, Cpu, Network]);
        assert!(s.frame && s.dividers);
        s.choose_style(Style::Classic, true);
        assert_eq!(s.order, [Cpu, Memory, Disk, Battery]);
        let mut desktop = Settings::default();
        desktop.choose_style(Style::Classic, false);
        assert_eq!(desktop.order, [Cpu, Memory, Disk, Network]);
    }
    #[test]
    fn disk_occupancy_is_independent_of_io_rate() {
        let drive = Drive {
            letter: 'C',
            free: 25,
            total: 100,
        };
        assert_eq!(drive.used_percent(), 75.);
        assert_eq!(Sample::default().values(Battery), [None, None]);
    }
    #[test]
    fn row_dividers_only_separate_distinct_metrics() {
        let mut s = Settings::default();
        let layout = |s: &Settings| Layout::new(s, 650, 1707, 1019, 48);
        let columns = |s: &Settings| layout(s).split_columns().map(|c| c.x).collect::<Vec<_>>();
        assert_eq!(columns(&s), [6]);
        s.sync_temperature(true);
        assert_eq!(columns(&s), [6, 60]);
        s.order = vec![Network, Memory, Gpu, Disk, Cpu];
        assert_eq!(columns(&s), [59]);
        let before = layout(&s);
        s.row_dividers = false;
        assert_eq!(layout(&s), before);
        s.order = vec![Network, Disk, Cpu];
        assert!(columns(&s).is_empty());
        s.order = ALL.to_vec();
        for style in [
            Style::Mini,
            Style::Compact,
            Style::Strip,
            Style::Graph,
            Style::Classic,
        ] {
            s.style = style;
            assert_eq!(layout(&s).style, style);
            assert!(columns(&s).is_empty());
        }
        s.style = Style::Graph;
        let narrow = Layout::new(&s, 520, 1707, 1019, 48);
        assert_eq!(narrow.style, Style::Stack);
        assert!(narrow.split_columns().next().is_some());
    }
    #[test]
    fn dividers_follow_columns_without_changing_hit_targets() {
        let mut s = Settings {
            order: ALL[..6].to_vec(),
            ..Default::default()
        };
        let layout = |s: &Settings| Layout::new(s, 520, 1707, 1019, 48);
        let stacked = layout(&s);
        assert_eq!(
            stacked.column_boundaries().collect::<Vec<_>>(),
            [60, 118, 171]
        );
        s.dividers = false;
        assert_eq!(layout(&s), stacked);
        s.dividers = true;
        s.style = Style::Strip;
        assert_eq!(layout(&s).column_boundaries().count(), 5);
        s.style = Style::Stack;
        s.order = vec![Memory, Cpu];
        assert_eq!(layout(&s).column_boundaries().count(), 0);
        s.order = vec![Network, Gpu, Cpu, Disk];
        assert_eq!(
            layout(&s).column_boundaries().collect::<Vec<_>>(),
            [59, 113]
        );
    }
    #[test]
    fn frame_padding_is_clickable_and_respects_taskbar_bounds() {
        let s = Settings {
            order: ALL[..6].to_vec(),
            ..Default::default()
        };
        let l = Layout::new(&s, 247, 1707, 1019, 48);
        assert_eq!((l.width, l.height, l.y), (231, 42, 1022));
        assert_eq!(l.hit(0, 0), Some(0));
        assert_eq!(l.hit(0, 20), Some(0));
        assert_eq!(l.hit(0, 21), Some(1));
        assert_eq!(l.hit(230, 41), Some(5));
        assert_eq!(l.hit(231, 41), None);
        assert!(Layout::new(&s, 246, 1707, 1019, 48).floating);
        assert_eq!(Layout::new(&s, 247, 1707, 1019, 38).height, 38);
    }
    #[test]
    fn every_layout() {
        for mask in 1..(1 << ALL.len()) {
            for style in [
                Style::Mini,
                Style::Compact,
                Style::Graph,
                Style::Strip,
                Style::Stack,
                Style::Classic,
            ] {
                let s = Settings {
                    style,
                    frame: false,
                    order: ALL
                        .into_iter()
                        .rev()
                        .filter(|m| mask & (1 << *m as u32) != 0)
                        .collect(),
                    ..Default::default()
                };
                let l = Layout::new(&s, 650, 1707, 1019, 48);
                assert_eq!(l.hit(-1, 0), None);
                assert_eq!(l.hit(l.width, 0), None);
                assert_eq!(l.hit(0, -1), None);
                assert_eq!(l.hit(0, style.height()), None);
                assert_eq!(l.cells.len(), s.order.len());
                for (i, c) in l.cells.iter().enumerate() {
                    assert_eq!(l.hit(c.x, c.y), Some(i));
                    assert_eq!(l.hit(c.x + c.width - 1, c.y + c.height - 1), Some(i));
                }
                assert_eq!(
                    l.cells.iter().map(|c| c.width * c.height).sum::<i32>(),
                    l.width * style.height()
                );
            }
        }
    }
    #[test]
    fn shrink_before_floating() {
        let s = Settings {
            style: Style::Graph,
            dock: Dock::Start,
            ..Default::default()
        };
        let l = Layout::new(&s, 270, 1707, 1019, 48);
        assert_eq!(l.style, Style::Stack);
        assert_eq!(l.x + l.width, 262);
        assert!(Layout::new(&s, 150, 1707, 1019, 48).floating);
        assert_eq!(Layout::new(&s, 550, 1707, 1019, 48).style, Style::Graph);
    }
    #[test]
    fn settings_roundtrip() {
        let path = std::env::temp_dir().join(format!("pulse-test-{}.json", std::process::id()));
        let mut s = Settings::default();
        for m in ALL {
            s.toggle(m);
        }
        s.save(&path).unwrap();
        s.mono = true;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        fs::write(&path, b"bad").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_file(path).unwrap();
    }
    #[test]
    fn time_to_full_requires_positive_charging_power() {
        let mut p = Power {
            ac: Some(true),
            charging: Some(true),
            capacity: Some([30000, 60000]),
            watts: Some(20.),
            ..Default::default()
        };
        assert_eq!(p.minutes_to_full(), Some(90));
        p.charging = Some(false);
        assert_eq!(p.minutes_to_full(), None);
        p.charging = Some(true);
        for w in [0., -3., 0.01, f64::NAN] {
            p.watts = Some(w);
            assert_eq!(p.minutes_to_full(), None);
        }
        p.watts = Some(20.);
        p.capacity = Some([60000, 60000]);
        assert_eq!(p.minutes_to_full(), None);
    }
    #[test]
    fn history_bound() {
        let mut h = History::default();
        for i in 0..100 {
            h.push(Sample {
                cpu: Some(i as f64),
                ..Default::default()
            });
        }
        assert_eq!(h.0.len(), 60);
        assert_eq!(h.0[0].cpu, Some(40.0));
    }
    #[test]
    fn rate_and_missing() {
        assert_eq!(value(Disk, Some(1536.), false), "1.5KB/s");
        assert_eq!(value(Cpu, None, false), "—");
        assert_eq!(value(Network, Some(0.), true), "0B");
    }
}
