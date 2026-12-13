//! GDI+ is used only for antialiased polylines and the translucent area below them.
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::{Gdi::HDC, GdiPlus::*};

pub struct GraphicsSession(usize);
impl GraphicsSession {
    pub fn start() -> Option<Self> {
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            SuppressExternalCodecs: 1,
            ..Default::default()
        };
        (unsafe { GdiplusStartup(&mut token, &input, null_mut()) } == 0).then(|| Self(token))
    }
}
impl Drop for GraphicsSession {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}

pub struct Line {
    pub rect: [i32; 4],
    pub slots: usize,
    pub max: f64,
    pub color: u32,
    pub dpi: i32,
    pub cursor: Option<usize>,
}
impl Line {
    pub fn draw(&self, dc: HDC, values: &[Option<f64>]) {
        let [left, top, width, height] = self.rect.map(|x| x as f32);
        let zoom = self.dpi as f32 / 96.;
        let large = height.abs() > 22. * zoom;
        let n = values.len().min(self.slots);
        let x = |i: usize| left + width * (self.slots - n + i) as f32 / (self.slots - 1) as f32;
        let mut mark = None;
        let mut points = Vec::with_capacity(n + 2);
        // SAFETY: dc is the current back buffer. GDI+ objects are released before GDI resumes.
        unsafe {
            let mut g = null_mut();
            if GdipCreateFromHDC(dc, &mut g) != 0 {
                return;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            let mut pen = null_mut();
            let mut fill = null_mut();
            let argb = 0xff000000 | self.color;
            if GdipCreatePen1(
                argb,
                zoom * if large { 1.9 } else { 1.3 },
                UnitPixel,
                &mut pen,
            ) != 0
            {
                GdipDeleteGraphics(g);
                return;
            }
            if large {
                GdipCreateLineBrush(
                    &PointF { X: left, Y: top },
                    &PointF {
                        X: left,
                        Y: top + height,
                    },
                    0xa0000000 | self.color,
                    0x22000000 | self.color,
                    WrapModeTile,
                    &mut fill,
                );
            }
            // A missing sample splits the path instead of inventing a value in between.
            for i in 0..=n {
                if let Some(num) = values.get(values.len() - n + i).copied().flatten() {
                    let point = PointF {
                        X: x(i),
                        Y: top + height * (1. - (num / self.max).clamp(0., 1.) as f32),
                    };
                    if i == self.cursor.unwrap_or(n - 1) {
                        mark = Some(point);
                    }
                    points.push(point);
                    continue;
                }
                let size = points.len();
                if size > 1 {
                    if !fill.is_null() {
                        points.push(PointF {
                            X: points[size - 1].X,
                            Y: top + height,
                        });
                        points.push(PointF {
                            X: points[0].X,
                            Y: top + height,
                        });
                        GdipFillPolygon(
                            g,
                            fill.cast(),
                            points.as_ptr(),
                            points.len() as i32,
                            FillModeAlternate,
                        );
                    }
                    GdipDrawLines(g, pen, points.as_ptr(), size as i32);
                }
                points.clear();
            }
            if let Some(p) = mark {
                let radius = zoom * if large { 3.2 } else { 1.5 };
                let mut dot = null_mut();
                if GdipCreateSolidFill(argb, &mut dot) == 0 {
                    GdipFillEllipse(
                        g,
                        dot.cast(),
                        p.X - radius,
                        p.Y - radius,
                        2. * radius,
                        2. * radius,
                    );
                    GdipDeleteBrush(dot.cast());
                }
            }
            if !fill.is_null() {
                GdipDeleteBrush(fill.cast());
            }
            GdipDeletePen(pen);
            GdipDeleteGraphics(g);
        }
    }
}
