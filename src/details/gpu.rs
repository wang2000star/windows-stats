//! PDH emits one row per process and GPU engine. Keep physical engines
//! separate even if multiple adapters have the same type and engine number.
use super::{Rows, process_names};
use crate::i18n::tr;
use std::collections::HashMap;
use std::ptr::null_mut;
use windows_sys::Win32::System::Performance::*;

#[derive(Clone, Default)]
pub struct Summary {
    pub dedicated: Option<f64>,
    pub shared: Option<f64>,
    pub engines: Vec<(String, f64)>,
}

fn values(
    counter: PDH_HCOUNTER,
    buf: &mut Vec<u64>,
) -> Option<impl Iterator<Item = (&[u16], f64)>> {
    if counter.is_null() {
        return None;
    }
    let mut count = 0;
    let mut bytes = (buf.len() * 8) as u32;
    // PDH pointers refer to this buffer only. Bound each name by the
    // remainder of the allocation, and finish iteration before reusing it.
    unsafe {
        let mut status = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut bytes,
            &mut count,
            if buf.is_empty() {
                null_mut()
            } else {
                buf.as_mut_ptr().cast()
            },
        );
        if status == PDH_MORE_DATA && bytes < 16 * 1024 * 1024 {
            buf.resize(bytes.div_ceil(8) as usize + 2048, 0);
            bytes = (buf.len() * 8) as u32;
            status = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                buf.as_mut_ptr().cast(),
            );
        }
        let start = buf.as_ptr() as usize;
        let end = start + buf.len() * 8;
        if status != 0
            || count == 0
            || count as usize > buf.len() * 8 / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
        {
            return None;
        }
        let items = std::slice::from_raw_parts(
            buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
            count as usize,
        );
        Some(items.iter().filter_map(move |item| {
            let p = item.szName as usize;
            if item.FmtValue.CStatus > 1 || p < start || p >= end || p % 2 != 0 {
                return None;
            }
            let value = item.FmtValue.Anonymous.doubleValue;
            if !value.is_finite() || value < 0. {
                return None;
            }
            let slice = std::slice::from_raw_parts(item.szName, (end - p) / 2);
            Some((&slice[..slice.iter().position(|&x| x == 0)?], value))
        }))
    }
}

pub(crate) fn memory(counter: PDH_HCOUNTER, buf: &mut Vec<u64>) -> Option<f64> {
    values(counter, buf)?
        .filter(|(n, _)| n.starts_with(&b"luid_".map(u16::from)))
        .map(|(_, v)| v)
        .reduce(|a, b| a + b)
}

fn label(engine: &[u16]) -> String {
    let full = String::from_utf16_lossy(engine);
    let kind = full
        .rsplit_once("_engtype_")
        .map_or(tr("Other", "其他"), |(_, v)| v);
    match kind.to_ascii_lowercase().as_str() {
        "" => tr("Unknown", "未分类"),
        "gdi render" => tr("GDI render", "GDI 渲染"),
        "3d" => "3D",
        "videodecode" => tr("Video decode", "视频解码"),
        "videoencode" => tr("Video encode", "视频编码"),
        "videoprocessing" => tr("Video processing", "视频处理"),
        "copy" => tr("Copy", "复制"),
        "compute" => tr("Compute", "计算"),
        _ => kind,
    }
    .into()
}

pub(crate) fn collect(
    counter: PDH_HCOUNTER,
    buf: &mut Vec<u64>,
    detail: Option<(&mut Summary, &mut Rows)>,
) -> Option<f64> {
    aggregate(values(counter, buf)?, detail, process_names)
}

fn aggregate<'a>(
    entries: impl Iterator<Item = (&'a [u16], f64)>,
    detail: Option<(&mut Summary, &mut Rows)>,
    resolve: impl FnOnce(&HashMap<u32, ()>) -> HashMap<u32, String>,
) -> Option<f64> {
    let mut totals = HashMap::<&[u16], f64>::new();
    let mut pids = HashMap::new();
    let mut active = Vec::new();
    let mut valid = false;
    for (name, v) in entries {
        let Some(rest) = name.strip_prefix(&b"pid_".map(u16::from)) else {
            continue;
        };
        let Some(i) = rest.iter().position(|&c| c == u16::from(b'_')) else {
            continue;
        };
        let engine = &rest[i + 1..];
        if !engine.starts_with(&b"luid_".map(u16::from)) {
            continue;
        }
        valid = true;
        // Most rows are idle. No strings, PID lookups or maps for them
        // when only the compact taskbar number is needed.
        if v == 0. && detail.is_none() {
            continue;
        }
        *totals.entry(engine).or_default() += v;
        if detail.is_some() && v > 0. {
            let Some(pid) = rest[..i].iter().try_fold(0u32, |n, &c| {
                let digit = (c as u32).checked_sub(u32::from(b'0'))?;
                if digit > 9 {
                    return None;
                }
                n.checked_mul(10)?.checked_add(digit)
            }) else {
                continue;
            };
            pids.insert(pid, ());
            active.push((pid, engine, v));
        }
    }
    if !valid {
        return None;
    }
    let peak = totals.values().copied().fold(0., f64::max).min(100.);
    if let Some((summary, rows)) = detail {
        let mut types = HashMap::<String, f64>::new();
        for (engine, n) in totals {
            let v = types.entry(label(engine)).or_default();
            *v = v.max(n.min(100.));
        }
        // Give named engines priority over an unnamed idle driver slot.
        if types.len() > 5 && types.get(tr("Unknown", "未分类")) == Some(&0.) {
            types.remove(tr("Unknown", "未分类"));
        }
        summary.engines = rank(types);
        if !active.is_empty() {
            let names = resolve(&pids);
            let mut grouped = HashMap::new();
            for (pid, engine, value) in active {
                let name = names
                    .get(&pid)
                    .filter(|s| !s.is_empty())
                    .cloned()
                    .unwrap_or_else(|| format!("PID {pid}"));
                *grouped.entry((name, engine)).or_insert(0.) += value;
            }
            let mut apps = HashMap::<String, f64>::new();
            for ((name, _), n) in grouped {
                let v = apps.entry(name).or_default();
                *v = v.max(n.min(100.));
            }
            *rows = rank(apps)
                .into_iter()
                .map(|(name, n)| {
                    (
                        name,
                        if n < 0.05 {
                            "<0.1%".into()
                        } else {
                            format!("{n:.1}%")
                        },
                    )
                })
                .collect();
        }
    }
    Some(peak)
}

fn rank(items: HashMap<String, f64>) -> Vec<(String, f64)> {
    let mut items: Vec<_> = items.into_iter().collect();
    items.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    items.truncate(5);
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }
    #[test]
    fn peaks_are_not_summed_across_adapters_or_engines() {
        let data = [
            (wide("pid_1_luid_A_phys_0_eng_0_engtype_3D"), 30.),
            (wide("pid_2_luid_A_phys_0_eng_0_engtype_3D"), 20.),
            (wide("pid_3_luid_A_phys_0_eng_0_engtype_3D"), 15.),
            (wide("pid_1_luid_B_phys_0_eng_0_engtype_3D"), 41.),
            (wide("pid_2_luid_B_phys_0_eng_1_engtype_VideoDecode"), 33.),
        ];
        let mut summary = Summary::default();
        let mut rows = vec![];
        let iter = || data.iter().map(|(n, v)| (n.as_slice(), *v));
        let peak = aggregate(iter(), Some((&mut summary, &mut rows)), |_| {
            HashMap::from([(1, "app".into()), (2, "app".into())])
        });
        assert_eq!(peak, Some(65.));
        assert_eq!(aggregate(iter(), None, |_| panic!()), peak);
        assert_eq!(
            summary.engines,
            [("3D".into(), 65.), ("Video decode".into(), 33.)]
        );
        assert_eq!(
            rows,
            [
                ("app".into(), "50.0%".into()),
                ("PID 3".into(), "15.0%".into())
            ]
        );
    }
    #[test]
    fn unnamed_driver_engine_has_a_visible_label() {
        assert_eq!(label(&wide("luid_0_phys_0_eng_5_engtype_")), "Unknown");
        assert_eq!(
            label(&wide("luid_0_phys_0_eng_6_engtype_GDI Render")),
            "GDI render"
        );
    }
    #[test]
    fn missing_data_and_idle_are_different() {
        let idle = wide("pid_3_luid_A_phys_0_eng_0_engtype_3D");
        assert_eq!(
            aggregate([(idle.as_slice(), 0.)].into_iter(), None, |_| panic!()),
            Some(0.)
        );
        assert_eq!(aggregate(std::iter::empty(), None, |_| panic!()), None);
    }
}
