//! Offline Store screenshots. Only fixtures and the production GDI renderer are used.
//! No capture of desktop pixels, process lists, device identifiers or user settings.
use super::*;
use crate::i18n::tr;
use crate::model::{Drive, Performance, Power, Sample};
use std::{
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::Graphics::GdiPlus::{
        GdipCreateBitmapFromHBITMAP, GdipDisposeImage, GdipSaveImageToFile,
    },
    core::GUID,
};

const W: i32 = 1600;
const H: i32 = 1440;
const GIB: f64 = 1073741824.;
fn sample(i: usize) -> Sample {
    let x = i as f64;
    let peak = |c: f64, w: f64| (-((x - c) / w).powi(2)).exp();
    let noise = ((i * 47 % 19) as f64) / 19.;
    let cpu = 10. + 10. * noise + 42. * peak(14., 3.) + 29. * peak(38., 5.) + 16. * peak(58., 4.);
    let ram = 51. + 3. * (x / 18.).sin() + if i >= 24 { 5. } else { 0. };
    let mut s = Sample {
        clock: [10, 28, i as u16],
        cpu: Some(cpu),
        kernel: Some(cpu * 0.22),
        cpu_means: [Some(25.8), Some(19.4), Some(16.1)],
        cpu_span_sec: 900,
        mhz: Some(3740),
        core_count: 16,
        ram: Some(ram),
        memory_gib: [32. * (1. - ram / 100.), 32.],
        temp: (!cfg!(feature = "store")).then_some(44. + cpu * 0.38),
        gpu: Some(9. + 12. * noise + 55. * peak(19., 8.) + 28. * peak(55., 9.)),
        net: [
            Some(
                (0.22
                    + 1.8 * noise
                    + 6.3 * peak(9., 4.)
                    + 3.4 * peak(36., 2.)
                    + 5.5 * peak(58., 4.))
                    * 1048576.,
            ),
            Some((30. + 120. * noise + 860. * peak(26., 2.) + 350. * peak(57., 4.)) * 1024.),
        ],
        traffic: [3.8 * GIB, 0.34 * GIB],
        link_count: 1,
        wifi: true,
        network_ok: true,
        uptime: 103440,
        battery: Power {
            percent: Some(82.),
            ac: Some(false),
            charging: Some(false),
            ..Default::default()
        },
        system_drive: Some(Drive {
            letter: 'C',
            free: 612 << 30,
            total: 952 << 30,
        }),
        performance: Some(Performance {
            clock: [10, 28, i as u16],
            commit: 21.8 * GIB,
            limit: 48. * GIB,
            cache: 8.6 * GIB,
            nonpaged: 0.83 * GIB,
            kernel: 1.28 * GIB,
            processes: 234,
            threads: 3126,
        }),
        ..Default::default()
    };
    for n in 0..s.core_count {
        s.cores[n] = (cpu * (0.32 + ((n * 7) % 16) as f64 / 11.)) as u8;
    }
    s
}
fn fixture(m: Metric) -> Details {
    let mut d = Details {
        metric: Some(m),
        extended: true,
        ..Default::default()
    };
    let rows = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    match m {
        Cpu => {
            d.rows = rows(&[
                ("Studio", "11.6%"),
                ("Browser", "7.8%"),
                ("Editor", "4.7%"),
                ("Music", "1.9%"),
                ("Terminal", "1.3%"),
            ]);
            d.extra = rows(&[
                (tr("P-cores", "性能核心"), "42.2% · 4.2 GHz"),
                (tr("E-cores", "能效核心"), "19.6% · 2.9 GHz"),
            ]);
        }
        Memory => {
            d.rows = rows(&[
                ("Browser", "3.7 GB"),
                ("Studio", "2.5 GB"),
                ("Editor", "1.2 GB"),
                ("Photos", "840 MB"),
                ("Music", "312 MB"),
            ]);
            d.extra = rows(&[
                (tr("Page file", "分页文件"), "1.2 GB / 16 GB"),
                (tr("Compression", "压缩进程驻留"), "326 MB"),
                (tr("Low memory", "低内存警报"), tr("No", "否")),
            ]);
        }
        Gpu => {
            d.gpu.dedicated = Some(2.3 * GIB);
            d.gpu.shared = Some(0.34 * GIB);
            d.gpu.engines = [
                ("3D", sample(59).gpu.unwrap()),
                (tr("Video decode", "视频解码"), 18.4),
                (tr("Copy", "复制"), 9.6),
                (tr("Compute", "计算"), 5.1),
            ]
            .map(|(k, v)| (k.to_owned(), v))
            .to_vec();
            d.rows = rows(&[
                ("Studio", "22.3%"),
                ("Browser", "11.1%"),
                ("Photos", "3.2%"),
                ("Editor", "2.1%"),
            ]);
        }
        Network => {
            let [down, up] = sample(59).net.map(Option::unwrap);
            let mut speeds = details::TrafficReport::default();
            for (name, a, b) in [
                ("Browser", 0.65, 0.18),
                ("Studio", 0.24, 0.14),
                ("Sync", 0.07, 0.64),
                ("Music", 0.03, 0.02),
                ("Editor", 0.01, 0.02),
            ] {
                speeds.rows.push((name.into(), [down * a, up * b]));
            }
            d.network = Some(details::NetworkDetails {
                status: tr("Online", "在线"),
                connections: tr("38", "38 条").into(),
                speeds: (!cfg!(feature = "store")).then_some(speeds),
                ..Default::default()
            });
            if cfg!(feature = "store") {
                d.rows = rows(&[
                    ("Browser", "20"),
                    ("Sync", "9"),
                    ("Studio", "6"),
                    ("Music", "3"),
                ]);
            }
            let rate = format!(
                "{} / {}",
                value(Network, Some(down), false),
                value(Network, Some(up), false)
            );
            d.extra = rows(&[
                (tr("Adapter", "接口"), "Wi-Fi"),
                (tr("Live ↓ / ↑", "实时 ↓ / ↑"), &rate),
                (tr("Link ↓ / ↑", "链路 ↓ / ↑"), "1.2 Gbps / 1.2 Gbps"),
                (crate::details::IP_KEY, ""),
                (crate::details::MAC_KEY, ""),
            ]);
        }
        _ => unreachable!(),
    }
    d
}

// A plain desktop backdrop with soft blue folds. The two windows are rendered
// independently so GDI and GDI+ use the same coordinate system as WM_PAINT.
fn backdrop(pixels: &mut [u32], left: i32, top: i32, width: i32, height: i32) {
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let (x, y) = (i as i32 % W, i as i32 / W);
        let (u, v) = (x as f32 / W as f32, y as f32 / H as f32);
        let dx = (left - x).max(x - left - width).max(0) as f32;
        let dy = (top + 12 - y).max(y - top - height - 12).max(0) as f32;
        let shade = 1. - 0.30 * (-(dx * dx + dy * dy) / 3400.).exp();
        let wave = v - 0.28 * (u * 5.1 + 0.45).sin() + 0.30 * u;
        let mut color = [165. - 96. * v, 202. - 83. * v, 242. - 46. * v];
        for (edge, base) in [
            (0.59, [100., 152., 227.]),
            (0.81, [63., 104., 197.]),
            (1.04, [51., 66., 152.]),
        ] {
            let d = wave - edge;
            let alpha = (d * 110. + 0.5).clamp(0., 1.);
            for k in 0..3 {
                color[k] = color[k] * (1. - alpha)
                    + alpha * (base[k] + 41. * (-d.abs() * 11.).exp() - 42. * d);
            }
        }
        let [r, g, b] = color.map(|v| (v * shade).clamp(0., 255.) as u32);
        *pixel = (r << 16) | (g << 8) | b;
    }
}
#[test]
#[ignore = "generate Store artwork with synthetic data"]
fn render_store_previews() {
    let _session = crate::chart::GraphicsSession::start().unwrap();
    for (language, dir) in [
        (
            crate::i18n::Language::English,
            "target/store-previews/en-US",
        ),
        (crate::i18n::Language::Chinese, "target/store-previews"),
    ] {
        language.activate();
        let dir = if cfg!(feature = "store") {
            dir.replace("store-previews", "store-msix-previews")
        } else {
            dir.to_string()
        };
        render_language(std::path::Path::new(&dir));
    }
}

fn render_language(dir: &std::path::Path) {
    std::fs::create_dir_all(dir).unwrap();
    let mut history = History::default();
    for i in 0..60 {
        history.push(sample(i));
    }
    let mut settings = Settings {
        order: vec![Cpu, Memory, Gpu, Disk, Network, Temperature, Battery],
        style: Style::Classic,
        wallpaper_tint: false,
        ..Default::default()
    };
    if cfg!(feature = "store") {
        settings.remove_sensor_options();
    }
    let layout = Layout::new(&settings, 900, 1100, 900, 48);
    for (name, m, dpi, dark) in [
        ("01-CPU", Cpu, 160, true),
        ("02-Network", Network, 140, true),
        ("03-Memory", Memory, 168, false),
        ("04-GPU", Gpu, 184, true),
    ] {
        let details = fixture(m);
        let view = View {
            addresses: false,
            gateway: Default::default(),
            temperature_chart: false,
            #[cfg(not(feature = "store"))]
            thermal: crate::thermal::Status::Live,
            scroll: 0,
            details: &details,
            pinned: false,
            history: &history,
            settings: &settings,
            layout: &layout,
            selected: Some(m),
            hover: None,
            scrub: None,
            dark,
            dpi,
        };
        let (cw, ch) = (
            px(336, dpi),
            px(content_height(settings.style, m, &details).unwrap(), dpi),
        );
        let (bw, bh) = (px(layout.width, dpi), px(layout.height, dpi));
        let top = (H - ch - bh - 16) / 2;
        assert!(top > 0);
        let path: Vec<u16> = dir
            .join(format!("{name}.png"))
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: all DIBs are local to this single-threaded test. No desktop
        // capture or window enumeration. Restore selections before freeing.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biWidth = W;
            info.bmiHeader.biHeight = -H;
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bmp.is_null());
            let old = SelectObject(dc, bmp);
            backdrop(
                std::slice::from_raw_parts_mut(bits.cast(), (W * H) as usize),
                (W - cw) / 2,
                top,
                cw,
                ch,
            );
            for (detail, width, height, y) in [(true, cw, ch, top), (false, bw, bh, top + ch + 16)]
            {
                let tmp = CreateCompatibleDC(dc);
                let image = CreateCompatibleBitmap(dc, width, height);
                assert!(!image.is_null());
                let prev = SelectObject(tmp, image);
                let font = GetCurrentObject(tmp, OBJ_FONT as u32);
                SetBkMode(tmp, TRANSPARENT as i32);
                let (ink, dim, line, bg) = match (dark, detail) {
                    (true, true) => (0xffffff, 0xdcdadd, 0x726f71, classic::DARK_BG),
                    (true, false) => (0xf4f7ff, 0xb3bfd0, 0x344158, 0x171f2d),
                    _ => (0x142033, 0x536579, 0xdde4ed, 0xfafcfe),
                };
                let canvas = Canvas {
                    dc: tmp,
                    dpi,
                    dark,
                    ink,
                    dim,
                    line,
                    detail,
                    classic: detail,
                };
                canvas.fill_pixels(
                    RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    bg,
                );
                if detail {
                    canvas.detail(&view, m)
                } else {
                    canvas.bar(&view)
                }
                let x = (W - width) / 2;
                let radius = px(FRAME_RADIUS, dpi);
                let region =
                    CreateRoundRectRgn(x, y, x + width + 1, y + height + 1, radius * 2, radius * 2);
                SelectClipRgn(dc, region);
                BitBlt(dc, x, y, width, height, tmp, 0, 0, SRCCOPY);
                SelectClipRgn(dc, null_mut());
                DeleteObject(region);
                SelectObject(tmp, font);
                SelectObject(tmp, prev);
                DeleteObject(image);
                DeleteDC(tmp);
            }
            SelectObject(dc, old);
            let mut png = null_mut();
            assert_eq!(GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut png), 0);
            let encoder = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            assert_eq!(
                GdipSaveImageToFile(png.cast(), path.as_ptr(), &encoder, null()),
                0
            );
            GdipDisposeImage(png.cast());
            DeleteObject(bmp);
            DeleteDC(dc);
        }
    }
}
