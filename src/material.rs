//! An opaque, softly tinted panel. The worker reads the local wallpaper once per
//! change, keeps a coarse color grid in RAM and never samples other windows.
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::null_mut,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{
        Gdi::*,
        GdiPlus::{
            GdipBitmapGetPixel, GdipCreateBitmapFromFile, GdipDisposeImage, GdipGetImageHeight,
            GdipGetImageWidth, GpBitmap,
        },
    },
    Storage::FileSystem::GetDriveTypeW,
    UI::WindowsAndMessaging::*,
};

const COLS: usize = 24;
const ROWS: usize = 15;
type Color = [u8; 3];
struct Palette {
    colors: [[Color; COLS]; ROWS],
    aspect: f32,
}
static PENDING: AtomicBool = AtomicBool::new(false);
static PALETTE: Mutex<Option<Palette>> = Mutex::new(None);

pub fn schedule(enabled: bool) {
    PENDING.store(enabled, Ordering::Relaxed);
    if !enabled {
        if let Ok(mut p) = PALETTE.lock() {
            *p = None;
        }
    }
}
pub fn refresh() {
    if PENDING.swap(false, Ordering::Relaxed) {
        let next = load();
        if let Ok(mut p) = PALETTE.lock() {
            *p = next;
        }
    }
}

struct Image(*mut GpBitmap);
impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0.cast());
        }
    }
}

fn load() -> Option<Palette> {
    let mut name = [0u16; 1024];
    // Only decode ordinary, local image files. Never consult UNC or remote drives.
    unsafe {
        if SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            name.len() as u32,
            name.as_mut_ptr().cast(),
            0,
        ) == 0
        {
            return None;
        }
        let n = name.iter().position(|&c| c == 0)?;
        if n < 4
            || name[1] != 58
            || name[2] != 92
            || GetDriveTypeW([name[0], 58, 92, 0].as_ptr()) != 3
        {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&name[..n]));
        if !matches!(
            path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "bmp"
        ) || path.metadata().ok()?.len() > 32 * 1024 * 1024
        {
            return None;
        }
        let mut bitmap = null_mut();
        if GdipCreateBitmapFromFile(name.as_ptr(), &mut bitmap) != 0 || bitmap.is_null() {
            return None;
        }
        let image = Image(bitmap);
        let (mut w, mut h) = (0, 0);
        if GdipGetImageWidth(image.0.cast(), &mut w) != 0
            || GdipGetImageHeight(image.0.cast(), &mut h) != 0
            || w == 0
            || h == 0
            || u64::from(w) * u64::from(h) > 36_000_000
        {
            return None;
        }
        let mut colors = [[[0; 3]; COLS]; ROWS];
        // Stratified samples avoid the large extra buffer of a resized bitmap.
        for (j, row) in colors.iter_mut().enumerate() {
            for (i, tile) in row.iter_mut().enumerate() {
                let mut sum = [0u32; 3];
                for dy in 0..4 {
                    for dx in 0..4 {
                        let x = (i * 8 + dx * 2 + 1) * w as usize / (8 * COLS);
                        let y = (j * 8 + dy * 2 + 1) * h as usize / (8 * ROWS);
                        let mut pixel = 0;
                        if GdipBitmapGetPixel(image.0, x as i32, y as i32, &mut pixel) != 0 {
                            return None;
                        }
                        for (k, shift) in [16, 8, 0].into_iter().enumerate() {
                            sum[k] += (pixel >> shift) & 255;
                        }
                    }
                }
                *tile = sum.map(|v| (v / 16) as u8);
            }
        }
        Some(Palette {
            colors,
            aspect: w as f32 / h as f32,
        })
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8)
}
impl Palette {
    fn sample(&self, x: f32, y: f32, screen_aspect: f32) -> Color {
        // Approximate Windows' centered "Fill" crop on the primary monitor.
        let scale = screen_aspect / self.aspect;
        let u = 0.5 + (x - 0.5) * scale.min(1.);
        let v = 0.5 + (y - 0.5) * (1. / scale).min(1.);
        let axis = |pos: f32, n: usize| {
            let f = (pos * n as f32 - 0.5).clamp(0., (n - 1) as f32);
            let a = f.floor() as usize;
            (a, (a + 1).min(n - 1), f - a as f32)
        };
        let (l, r, tx) = axis(u, COLS);
        let (t, b, ty) = axis(v, ROWS);
        let row = |j: usize| mix(self.colors[j][l], self.colors[j][r], tx);
        mix(row(t), row(b), ty)
    }
}

fn tone(dark: bool, y: f32, source: Option<Color>) -> Color {
    let (top, bottom, weight) = if dark {
        ([52, 51, 55], [45, 44, 49], 0.22)
    } else {
        ([255, 255, 255], [249, 249, 252], 0.09)
    };
    mix(
        mix(top, bottom, y),
        source.unwrap_or([162, 146, 137]),
        weight,
    )
}

// A small triangle mesh lets GDI interpolate the smooth background at native DPI.
pub fn draw(hwnd: HWND, dc: HDC, bounds: RECT, dark: bool) {
    const NX: usize = 7;
    const NY: usize = 11;
    let mut wr = RECT::default();
    let (sw, sh) = unsafe {
        if GetWindowRect(hwnd, &mut wr) == 0 {
            return;
        }
        (
            GetSystemMetrics(SM_CXSCREEN).max(1) as f32,
            GetSystemMetrics(SM_CYSCREEN).max(1) as f32,
        )
    };
    let Ok(palette) = PALETTE.lock() else {
        return;
    };
    let mut vertices = [TRIVERTEX::default(); NX * NY];
    for (i, vertex) in vertices.iter_mut().enumerate() {
        let x = (i % NX) as i32 * bounds.right / (NX - 1) as i32;
        let y = (i / NX) as i32 * bounds.bottom / (NY - 1) as i32;
        let src = palette
            .as_ref()
            .map(|p| p.sample((wr.left + x) as f32 / sw, (wr.top + y) as f32 / sh, sw / sh));
        let [r, g, b] = tone(dark, (i / NX) as f32 / (NY - 1) as f32, src);
        *vertex = TRIVERTEX {
            x,
            y,
            Red: u16::from(r) << 8,
            Green: u16::from(g) << 8,
            Blue: u16::from(b) << 8,
            Alpha: 0,
        };
    }
    drop(palette);
    let mesh: [GRADIENT_TRIANGLE; (NX - 1) * (NY - 1) * 2] = std::array::from_fn(|i| {
        let a = (i / 2 + i / 2 / (NX - 1)) as u32;
        let b = a + NX as u32;
        GRADIENT_TRIANGLE {
            Vertex1: a + 1,
            Vertex2: b,
            Vertex3: if i % 2 == 0 { a } else { b + 1 },
        }
    });
    // The caller has already filled a solid fallback in case the driver declines.
    unsafe {
        GdiGradientFill(
            dc,
            vertices.as_ptr(),
            vertices.len() as u32,
            mesh.as_ptr().cast(),
            mesh.len() as u32,
            GRADIENT_FILL_TRIANGLE,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bright_and_dark_wallpapers_preserve_text_contrast() {
        for y in [0., 0.5, 1.] {
            assert!(tone(true, y, Some([255; 3])).iter().all(|&v| v <= 100));
            assert!(tone(false, y, Some([0; 3])).iter().all(|&v| v >= 225));
        }
    }
    #[test]
    fn sampling_clamps_screen_edges_and_interpolates() {
        let mut p = Palette {
            colors: [[[0; 3]; COLS]; ROWS],
            aspect: 1.,
        };
        p.colors[0][0] = [200; 3];
        assert_eq!(p.sample(-0.1, 0., 1.), [200; 3]);
        assert_eq!(p.sample(1., 1., 1.), [0; 3]);
        assert_eq!(p.sample(1. / COLS as f32, 0., 1.), [100; 3]);
    }
}
