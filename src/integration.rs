use crate::i18n::tr;
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::Registry::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}
fn command(path: &Path) -> Vec<u16> {
    let mut line = vec![34];
    line.extend(path.as_os_str().encode_wide());
    line.extend([34, 0]);
    line
}

const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const ENTRY: *const u16 = w!("PulseRust");
pub fn login_enabled() -> Result<bool, &'static str> {
    let path = std::env::current_exe()
        .map_err(|_| tr("Cannot locate the application.", "无法定位主程序。"))?;
    let mut entry = [0u16; 512];
    let mut size = size_of_val(&entry) as u32;
    // SAFETY: RegGetValueW receives the length of the writable buffer in bytes.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            ENTRY,
            RRF_RT_REG_SZ,
            null_mut(),
            entry.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND => Ok(false),
        ERROR_SUCCESS if entry.get(..size as usize / 2) == Some(command(&path).as_slice()) => {
            Ok(true)
        }
        ERROR_SUCCESS => Err(tr(
            "A different copy of Pulse is set to start at sign-in. Disable that option in the other copy first.",
            "已有其他路径的 PulseRust 登录项。请先在原版本中关闭自启。",
        )),
        _ => Err(tr(
            "Cannot read your startup entry.",
            "无法读取当前用户的登录项。",
        )),
    }
}
pub fn toggle_login() -> Result<(), &'static str> {
    let enabled = login_enabled()?;
    let path = std::env::current_exe()
        .map_err(|_| tr("Cannot locate the application.", "无法定位主程序。"))?;
    let line = command(&path);
    if !enabled && line.len() > 260 {
        return Err(tr(
            "Move Pulse to a shorter path before enabling launch at sign-in.",
            "程序路径太长，请移到较短的路径后再开启登录启动。",
        ));
    }
    // SAFETY: only the named value for this executable is modified; no elevated startup entry.
    let result = unsafe {
        if enabled {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, ENTRY)
        } else {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                ENTRY,
                REG_SZ,
                line.as_ptr().cast(),
                (line.len() * 2) as u32,
            )
        }
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(tr(
            "Cannot update your startup entry.",
            "无法更改当前用户的登录项。",
        ))
    }
}

pub fn notify(bar: HWND, message: &str) {
    let text = wide(OsStr::new(message));
    unsafe {
        MessageBoxW(
            bar,
            text.as_ptr(),
            crate::APP_TITLE,
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

pub fn about(bar: HWND) {
    let url = tr(
        "https://wfz521.com/pulse/license-1.0.html",
        "https://wfz521.com/pulse/zh-CN/license-1.0.html",
    );
    let text = format!(
        "{} {}\n© 2026 wang2000star\n\n{}\n\n{}",
        if cfg!(feature = "store") {
            "Pulse Metrics"
        } else {
            "Pulse Rust"
        },
        env!("CARGO_PKG_VERSION"),
        tr(
            "Free for noncommercial use. Commercial use, including internal business use, requires prior written permission or a valid paid commercial license.",
            "非商业用途免费。商业使用（包括企业内部业务使用）须事先取得书面许可或购买有效的商业许可证。"
        ),
        tr(
            "Open the license and contact options in your browser?",
            "在浏览器中查看完整许可条款和授权咨询方式？"
        )
    );
    let message = wide(OsStr::new(&text));
    // Only open the project's fixed HTTPS page after an explicit request.
    let choice = unsafe {
        MessageBoxW(
            bar,
            message.as_ptr(),
            crate::APP_TITLE,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if choice == IDYES {
        let page = wide(OsStr::new(url));
        if unsafe {
            ShellExecuteW(
                bar,
                w!("open"),
                page.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        } as isize
            <= 32
        {
            notify(bar, url);
        }
    }
}

pub fn temperature_action(bar: HWND) {
    if cfg!(feature = "store") || crate::thermal::status() != crate::thermal::Status::Missing {
        crate::thermal::retry();
        return;
    }
    let path = std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name("Pulse.Thermal.msi"));
    let Some(path) = path.filter(|p| p.is_file()) else {
        notify(
            bar,
            tr(
                "Install the CPU temperature service using Pulse.Thermal.msi from the full download.",
                "请使用完整发布包中的 Pulse.Thermal.msi 安装 CPU 温度服务。",
            ),
        );
        return;
    };
    let msi = wide(path.as_os_str());
    if unsafe { ShellExecuteW(bar, w!("open"), msi.as_ptr(), null(), null(), SW_SHOWNORMAL) }
        as isize
        <= 32
    {
        notify(
            bar,
            tr(
                "Cannot open the service installer. Check the file location and Windows Installer.",
                "无法打开温度服务安装包，请检查 Windows Installer 和文件位置。",
            ),
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_path_is_quoted() {
        let path = Path::new(r"C:\应用 程序\Pulse-Rust.exe");
        assert_eq!(
            command(path),
            wide(OsStr::new(r#""C:\应用 程序\Pulse-Rust.exe""#))
        );
    }
}
