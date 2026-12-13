//! Small original line icons in a 20 × 20 coordinate space.
use crate::model::Metric;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::{Gdi::HDC, GdiPlus::*};

pub enum Icon {
    Metric(Metric),
    Pin,
    Close,
    Plug,
    Down,
    Up,
}

struct Drawing(*mut GpGraphics);
impl Drawing {
    fn new(dc: HDC) -> Option<Self> {
        unsafe {
            let mut g = null_mut();
            if GdipCreateFromHDC(dc, &mut g) != 0 {
                return None;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            Some(Self(g))
        }
    }
}
impl Drop for Drawing {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.0);
        }
    }
}
pub fn ring(dc: HDC, rect: [i32; 4], stroke: i32, track: u32, segments: &[(f64, u32)]) {
    let Some(drawing) = Drawing::new(dc) else {
        return;
    };
    let g = drawing.0;
    let [x, y, w, h] = rect.map(|v| v as f32);
    // One pen for the track and its colored segments, clipped at 100%.
    unsafe {
        let mut pen = null_mut();
        if GdipCreatePen1(0xff000000 | track, stroke as f32, UnitPixel, &mut pen) != 0 {
            return;
        }
        GdipDrawEllipse(g, pen, x, y, w, h);
        let mut start = -90_f32;
        for &(percent, color) in segments {
            let sweep = (3.6 * percent as f32).clamp(0., 270. - start);
            if sweep > 0. {
                GdipSetPenColor(pen, 0xff000000 | color);
                GdipDrawArc(g, pen, x, y, w, h, start, sweep);
                start = (start + sweep).min(270.);
            }
        }
        GdipDeletePen(pen);
    }
}
pub fn rounded(dc: HDC, rect: [i32; 4], radius: i32, color: u32) {
    let Some(drawing) = Drawing::new(dc) else {
        return;
    };
    let g = drawing.0;
    let [x, y, w, h] = rect.map(|v| v as f32);
    let d = (2. * radius as f32).min(w).min(h);
    if d <= 0. {
        return;
    }
    // SAFETY: GDI+ is initialized for the lifetime of the UI; no HDC calls
    // interleave with this drawing. Delete the brush and path before returning.
    unsafe {
        // Use pixel edges for filled paths so opposite edges have equal thickness.
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut brush = null_mut();
        let mut path = null_mut();
        if GdipCreateSolidFill(0xff000000 | color, &mut brush) != 0 {
            return;
        }
        if GdipCreatePath(FillModeAlternate, &mut path) == 0 {
            for (left, top, angle) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                GdipAddPathArc(path, left, top, d, d, angle, 90.);
            }
            GdipClosePathFigure(path);
            GdipFillPath(g, brush.cast(), path);
            GdipDeletePath(path);
        }
        GdipDeleteBrush(brush.cast());
    }
}
pub fn icon(dc: HDC, kind: Icon, x: i32, y: i32, size: i32, color: u32) {
    let Some(drawing) = Drawing::new(dc) else {
        return;
    };
    let g = drawing.0;
    let z = size as f32 / 20.;
    let (x, y) = (x as f32, y as f32);
    // SAFETY: pen and graphics are private to this call. Coordinates below
    // never refer to memory outside the local path slices.
    unsafe {
        let mut pen = null_mut();
        if GdipCreatePen1(0xff000000 | color, 1.65 * z, UnitPixel, &mut pen) != 0 {
            return;
        }
        GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
        GdipSetPenLineJoin(pen, LineJoinRound);
        let line = |p: &[(i32, i32)]| {
            let points: Vec<_> = p
                .iter()
                .map(|&(a, b)| PointF {
                    X: x + a as f32 * z,
                    Y: y + b as f32 * z,
                })
                .collect();
            GdipDrawLines(g, pen, points.as_ptr(), points.len() as i32);
        };
        let circle = |a: f32, b: f32, r: f32| {
            GdipDrawEllipse(
                g,
                pen,
                x + (a - r) * z,
                y + (b - r) * z,
                2. * r * z,
                2. * r * z,
            );
        };
        match kind {
            Icon::Metric(Metric::Cpu) => {
                line(&[(4, 4), (16, 4), (16, 16), (4, 16), (4, 4)]);
                line(&[(7, 7), (13, 7), (13, 13), (7, 13), (7, 7)]);
                for i in [7, 10, 13] {
                    for (a, b) in [(2, 4), (16, 18)] {
                        line(&[(a, i), (b, i)]);
                        line(&[(i, a), (i, b)]);
                    }
                }
            }
            Icon::Metric(Metric::Memory) => {
                line(&[(2, 5), (18, 5), (18, 14), (2, 14), (2, 5)]);
                for i in [6, 10, 14] {
                    line(&[(i, 8), (i, 11)]);
                }
                for i in [4, 7, 13, 16] {
                    line(&[(i, 14), (i, 16)]);
                }
            }
            Icon::Metric(Metric::Gpu) => {
                line(&[(1, 3), (3, 3), (3, 15), (1, 15)]);
                line(&[(3, 5), (18, 5), (18, 14), (3, 14)]);
                line(&[(6, 16), (12, 16)]);
                circle(9., 9.5, 2.6);
                line(&[(15, 8), (15, 11)]);
            }
            Icon::Metric(Metric::Temperature) => {
                line(&[(7, 11), (7, 5), (8, 3), (10, 2), (12, 3), (13, 5), (13, 11)]);
                GdipDrawArc(
                    g,
                    pen,
                    x + 5.75 * z,
                    y + 9.5 * z,
                    8.5 * z,
                    8.5 * z,
                    -45.,
                    270.,
                );
                line(&[(10, 7), (10, 14)]);
                circle(10., 14., 1.1);
            }
            Icon::Metric(Metric::Battery) => {
                line(&[(2, 5), (16, 5), (16, 15), (2, 15), (2, 5)]);
                line(&[(18, 8), (18, 12)]);
                for i in [5, 8, 11] {
                    line(&[(i, 8), (i, 12)]);
                }
            }
            Icon::Metric(Metric::Disk) => {
                line(&[
                    (2, 11),
                    (5, 4),
                    (15, 4),
                    (18, 11),
                    (18, 16),
                    (2, 16),
                    (2, 11),
                    (18, 11),
                ]);
                line(&[(5, 13), (6, 13)]);
                line(&[(9, 13), (9, 13)]);
            }
            Icon::Metric(Metric::Network) => {
                line(&[(6, 3), (6, 17)]);
                line(&[(2, 13), (6, 17), (10, 13)]);
                line(&[(14, 17), (14, 3)]);
                line(&[(10, 7), (14, 3), (18, 7)]);
            }
            Icon::Pin => {
                line(&[
                    (7, 2),
                    (17, 12),
                    (14, 12),
                    (10, 16),
                    (4, 10),
                    (8, 6),
                    (7, 2),
                ]);
                line(&[(7, 13), (2, 18)]);
            }
            Icon::Plug => {
                line(&[(6, 2), (6, 7), (14, 7), (14, 2)]);
                line(&[
                    (4, 7),
                    (16, 7),
                    (15, 12),
                    (12, 15),
                    (8, 15),
                    (5, 12),
                    (4, 7),
                ]);
                line(&[(10, 15), (10, 19)]);
            }
            Icon::Close => {
                line(&[(5, 5), (15, 15)]);
                line(&[(5, 15), (15, 5)]);
            }
            Icon::Down => {
                line(&[(10, 3), (10, 17)]);
                line(&[(4, 11), (10, 17), (16, 11)]);
            }
            Icon::Up => {
                line(&[(10, 17), (10, 3)]);
                line(&[(4, 9), (10, 3), (16, 9)]);
            }
        }
        GdipDeletePen(pen);
    }
}
