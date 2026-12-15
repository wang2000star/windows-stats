//! On-demand Windows service. Only this background thread waits for the pipe.
//! The GUI and ordinary sampler never wait for SCM or sensor initialization.
use std::{
    fs::{File, OpenOptions},
    io::Read,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::null,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
    thread,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Storage::FileSystem::SECURITY_ANONYMOUS,
        System::{Pipes::GetNamedPipeServerProcessId, Services::*},
    },
    core::w,
};

static SERVICE_PID: AtomicU32 = AtomicU32::new(0);
static ENABLED: AtomicBool = AtomicBool::new(false);
static WORKER: std::sync::OnceLock<thread::Thread> = std::sync::OnceLock::new();

pub fn enabled() -> bool {
    ENABLED.load(Relaxed)
}

pub(crate) fn network_pipe() -> Option<File> {
    let expected = SERVICE_PID.load(Relaxed);
    if !enabled() || expected == 0 {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .security_qos_flags(SECURITY_ANONYMOUS)
        .open(r"\\.\pipe\PulseRust.Net.v1")
        .ok()?;
    let mut pid = 0;
    let ok = unsafe { GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid) };
    (ok != 0 && pid == expected).then_some(file)
}

static READING: AtomicU64 = AtomicU64::new(0);
static STATE: AtomicU8 = AtomicU8::new(Status::Connecting as u8);
#[repr(u8)]
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Status {
    Disabled,
    Connecting,
    Missing,
    Failed,
    Live,
    NoSensor,
}
pub fn status() -> Status {
    if !enabled() {
        return Status::Disabled;
    }
    match STATE.load(Relaxed) {
        x if x == Status::Missing as u8 => Status::Missing,
        x if x == Status::Failed as u8 => Status::Failed,
        x if x == Status::Live as u8 => Status::Live,
        x if x == Status::NoSensor as u8 => Status::NoSensor,
        _ => Status::Connecting,
    }
}
pub fn word() -> u64 {
    if enabled() { READING.load(Relaxed) } else { 0 }
}

struct Handle(SC_HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}

pub fn missing() -> bool {
    matches!(open_service(), Err(Status::Missing))
}

fn open_service() -> Result<Handle, Status> {
    // Only start/query this named service. No changes to configuration or credentials.
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(Status::Failed);
        }
        let scm = Handle(scm);
        let h = OpenServiceW(
            scm.0,
            w!("PulseRustThermal"),
            SERVICE_START | SERVICE_QUERY_STATUS,
        );
        if h.is_null() {
            return Err(if GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST {
                Status::Missing
            } else {
                Status::Failed
            });
        }
        Ok(Handle(h))
    }
}

fn connect() -> Result<File, Status> {
    let service = open_service()?;
    unsafe {
        if !enabled() {
            return Err(Status::Disabled);
        }
        if StartServiceW(service.0, 0, null()) == 0
            && GetLastError() != ERROR_SERVICE_ALREADY_RUNNING
        {
            return Err(Status::Failed);
        }
    }
    STATE.store(Status::Connecting as u8, Relaxed);
    for _ in 0..60 {
        if !enabled() {
            return Err(Status::Disabled);
        }
        let mut info = SERVICE_STATUS_PROCESS::default();
        let mut used = 0;
        // Check both the service state and the server PID before accepting data.
        unsafe {
            if QueryServiceStatusEx(
                service.0,
                SC_STATUS_PROCESS_INFO,
                std::ptr::addr_of_mut!(info).cast(),
                size_of_val(&info) as u32,
                &mut used,
            ) == 0
                || info.dwCurrentState == SERVICE_STOPPED
            {
                return Err(Status::Failed);
            }
        }
        if info.dwCurrentState == SERVICE_RUNNING && info.dwProcessId != 0 {
            if let Ok(file) = OpenOptions::new()
                .read(true)
                .security_qos_flags(SECURITY_ANONYMOUS)
                .open(r"\\.\pipe\PulseRust.Cpu.v2")
            {
                let mut pid = 0;
                if unsafe { GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid) } != 0
                    && pid == info.dwProcessId
                {
                    SERVICE_PID.store(pid, Relaxed);
                    return Ok(file);
                }
                return Err(Status::Failed);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(Status::Failed)
}

fn stream(mut pipe: File) -> Status {
    let mut bytes = [0; 8];
    let mut missing = false;
    while enabled() && pipe.read_exact(&mut bytes).is_ok() && enabled() {
        let word = u64::from_le_bytes(bytes);
        missing = word == 0;
        READING.store(word, Relaxed);
        STATE.store(
            if missing {
                Status::NoSensor
            } else {
                Status::Live
            } as u8,
            Relaxed,
        );
    }
    SERVICE_PID.store(0, Relaxed);
    READING.store(0, Relaxed);
    if missing {
        Status::NoSensor
    } else {
        Status::Failed
    }
}

pub fn configure(active: bool) {
    ENABLED.store(active, Relaxed);
    if !active {
        READING.store(0, Relaxed);
        return;
    }
    STATE.store(Status::Connecting as u8, Relaxed);
    // No worker until opt-in. Reuse one reader across toggles and retries.
    if let Some(worker) = WORKER.get() {
        worker.unpark();
        return;
    }
    WORKER.get_or_init(|| {
        thread::spawn(|| {
            let mut failures = 0u32;
            loop {
                while !enabled() {
                    failures = 0;
                    thread::park();
                }
                let result = connect().map_or_else(|e| e, stream);
                STATE.store(result as u8, Relaxed);
                let wait = match result {
                    Status::Missing => 5,
                    Status::NoSensor => 300,
                    _ => {
                        failures = failures.saturating_add(1);
                        if failures <= 2 { 2 } else { 60 }
                    }
                };
                thread::park_timeout(Duration::from_secs(wait));
            }
        })
        .thread()
        .clone()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "uses the installed portable service with the GUI closed"]
    fn live_monitoring_switch() {
        fn wait_until(ready: impl Fn() -> bool) {
            for _ in 0..100 {
                if ready() {
                    return;
                }
                thread::sleep(Duration::from_millis(150));
            }
            panic!(
                "Timed out waiting for monitoring state, status {:?}",
                status()
            );
        }
        configure(false);
        assert!(WORKER.get().is_none());
        assert!(network_pipe().is_none());
        for _ in 0..2 {
            configure(true);
            wait_until(|| matches!(status(), Status::Live | Status::NoSensor));
            assert_ne!(SERVICE_PID.load(Relaxed), 0);
            configure(false);
            assert_eq!(status(), Status::Disabled);
            assert_eq!(word(), 0);
            assert!(network_pipe().is_none());
            wait_until(|| SERVICE_PID.load(Relaxed) == 0);
        }
    }

    #[test]
    #[ignore = "uses the locally installed service while the UI is closed"]
    fn live_temperature() {
        use windows_sys::Win32::System::SystemInformation::GetTickCount64;
        ENABLED.store(true, Relaxed);
        let mut pipe = connect().unwrap();
        for _ in 0..3 {
            let mut word = [0u8; 8];
            pipe.read_exact(&mut word).unwrap();
            let temp =
                crate::sensors::decode_temp(u64::from_le_bytes(word), unsafe { GetTickCount64() })
                    .unwrap();
            println!("CPU package: {temp} °C");
        }
    }
}
