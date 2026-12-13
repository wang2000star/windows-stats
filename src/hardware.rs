//! Read-only, on-demand battery and disk telemetry. No device remains open between samples.
use crate::details::size;
use crate::i18n::tr;
use std::{
    mem::{offset_of, size_of},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE},
        Storage::{
            FileSystem::*,
            Nvme::{NVME_HEALTH_INFO_LOG, NVME_LOG_PAGE_HEALTH_INFO},
        },
        System::{IO::DeviceIoControl, Ioctl::*, Power::*},
    },
    core::GUID,
};

pub type Rows = Vec<(String, String)>;
struct Device(HANDLE);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Device {
    fn list(class: &GUID, access: u32) -> Vec<Self> {
        let mut len = 0;
        let mut devices = vec![];
        // CM returns a double-NUL-terminated list. Validate each terminator before opening.
        unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut len, class, null(), 0) != 0
                || !(2..=65536).contains(&len)
            {
                return devices;
            }
            let mut paths = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(class, null(), paths.as_mut_ptr(), len, 0) != 0 {
                return devices;
            }
            for path in paths.split_inclusive(|c| *c == 0).take(16) {
                if path.len() < 2 || path.last() != Some(&0) {
                    break;
                }
                let h = CreateFileW(
                    path.as_ptr(),
                    access,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                );
                if h != INVALID_HANDLE_VALUE {
                    devices.push(Self(h));
                }
            }
        }
        devices
    }
    // SAFETY: inputs must be initialized C records. Outputs must accept any bit pattern.
    unsafe fn query<I, O>(&self, code: u32, input: &I, output: &mut O) -> Option<usize> {
        let mut returned = 0;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                std::ptr::from_ref(input).cast(),
                size_of::<I>() as u32,
                std::ptr::from_mut(output).cast(),
                size_of::<O>() as u32,
                &mut returned,
                null_mut(),
            )
        };
        (ok != 0 && returned as usize <= size_of::<O>()).then_some(returned as usize)
    }
    fn property(&self, id: i32) -> Option<Vec<u8>> {
        let input = STORAGE_PROPERTY_QUERY {
            PropertyId: id,
            QueryType: PropertyStandardQuery,
            ..Default::default()
        };
        let mut result = [0u8; 1024];
        let n = unsafe { self.query(IOCTL_STORAGE_QUERY_PROPERTY, &input, &mut result) }?;
        Some(result[..n].to_vec())
    }
}

fn valid(n: u32) -> bool {
    n > 0 && n != u32::MAX
}
fn capacity_ratio(full: u32, design: u32) -> Option<f64> {
    (valid(full) && valid(design)).then(|| full as f64 * 100. / design as f64)
}
pub fn battery() -> Rows {
    let mut rows = vec![];
    for dev in Device::list(&GUID_DEVICE_BATTERY, GENERIC_READ) {
        let mut tag = 0u32;
        // All battery records below contain only integers. Ignore partial replies.
        unsafe {
            if dev.query(IOCTL_BATTERY_QUERY_TAG, &0u32, &mut tag) != Some(4) || tag == 0 {
                continue;
            }
            let mut req = BATTERY_QUERY_INFORMATION {
                BatteryTag: tag,
                InformationLevel: BatteryInformation,
                AtRate: 0,
            };
            let mut info = BATTERY_INFORMATION::default();
            if dev.query(IOCTL_BATTERY_QUERY_INFORMATION, &req, &mut info)
                != Some(size_of_val(&info))
                || info.Capabilities & BATTERY_SYSTEM_BATTERY == 0
            {
                continue;
            }
            if info.Capabilities & BATTERY_CAPACITY_RELATIVE == 0 && valid(info.DesignedCapacity) {
                rows.push((
                    tr("Design capacity", "设计容量").into(),
                    format!("{:.2} Wh", info.DesignedCapacity as f64 / 1000.),
                ));
            }
            if let Some(ratio) = capacity_ratio(info.FullChargedCapacity, info.DesignedCapacity) {
                rows.push((
                    tr("Full / design", "满充 / 设计").into(),
                    format!("{ratio:.1}%"),
                ));
            }
            if valid(info.CycleCount) {
                rows.push((
                    tr("Cycle count", "循环次数").into(),
                    info.CycleCount.to_string(),
                ));
            }
            let wait = BATTERY_WAIT_STATUS {
                BatteryTag: tag,
                ..Default::default()
            };
            let mut status = BATTERY_STATUS::default();
            if dev.query(IOCTL_BATTERY_QUERY_STATUS, &wait, &mut status)
                == Some(size_of_val(&status))
                && valid(status.Voltage)
            {
                rows.push((
                    tr("Voltage", "电压").into(),
                    format!("{:.2} V", status.Voltage as f64 / 1000.),
                ));
                if info.Capabilities & BATTERY_CAPACITY_RELATIVE == 0 && status.Rate != i32::MIN {
                    rows.push((
                        tr("Est. current", "估算电流").into(),
                        format!(
                            "{:.0} mA",
                            status.Rate.unsigned_abs() as f64 * 1000. / status.Voltage as f64
                        ),
                    ));
                }
            }
            req.InformationLevel = BatteryTemperature;
            let mut kelvin = 0u32;
            if dev.query(IOCTL_BATTERY_QUERY_INFORMATION, &req, &mut kelvin) == Some(4)
                && (2332..=3732).contains(&kelvin)
            {
                rows.push((
                    tr("Battery temp.", "电池温度").into(),
                    format!("{:.1} °C", kelvin as f64 / 10. - 273.15),
                ));
            } else {
                rows.push((
                    tr("Battery temp.", "电池温度").into(),
                    tr("Not reported", "设备未提供").into(),
                ));
            }
            // System power readings are aggregate. Do not silently merge two packs.
            break;
        }
    }
    rows
}

fn read32(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn log_payload(buf: &[u8]) -> Option<&[u8]> {
    let base = offset_of!(STORAGE_PROTOCOL_DATA_DESCRIPTOR, ProtocolSpecificData);
    let at = |field| read32(buf, base + field);
    if at(offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolType))? != ProtocolTypeNvme as u32
        || at(offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, DataType))? != NVMeDataTypeLogPage as u32
    {
        return None;
    }
    let off = at(offset_of!(
        STORAGE_PROTOCOL_SPECIFIC_DATA,
        ProtocolDataOffset
    ))? as usize;
    let length = at(offset_of!(
        STORAGE_PROTOCOL_SPECIFIC_DATA,
        ProtocolDataLength
    ))? as usize;
    if off < size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() || length < 512 {
        return None;
    }
    let page = buf.get(base + off..base + off + 512)?;
    (!page.iter().all(|&b| b == 0) && !page.iter().all(|&b| b == 255)).then_some(page)
}
fn nvme(dev: &Device) -> Option<Vec<u8>> {
    // Standard NVMe health log, via Windows' read-only storage property query.
    let mut request = [0u32; 140];
    request[1] = PropertyStandardQuery as u32;
    request[2] = ProtocolTypeNvme as u32;
    request[3] = NVMeDataTypeLogPage as u32;
    request[4] = NVME_LOG_PAGE_HEALTH_INFO as u32;
    request[6] = size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() as u32;
    request[7] = 512;
    for kind in [
        StorageAdapterProtocolSpecificProperty,
        StorageDeviceProtocolSpecificProperty,
    ] {
        request[0] = kind as u32;
        let mut output = [0u8; 1024];
        if let Some(n) = unsafe { dev.query(IOCTL_STORAGE_QUERY_PROPERTY, &request, &mut output) } {
            if let Some(page) = log_payload(&output[..n]) {
                return Some(page.to_vec());
            }
        }
    }
    None
}
fn temperature(dev: &Device) -> Option<i16> {
    let b = dev.property(StorageDeviceTemperatureProperty)?;
    let i = offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo)
        + offset_of!(STORAGE_TEMPERATURE_INFO, Temperature);
    let v = i16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?);
    (-30..=125).contains(&v).then_some(v)
}
fn health(dev: &Device) -> Option<&'static str> {
    let b = dev.property(StorageDeviceManagementStatus)?;
    let h = read32(&b, offset_of!(STORAGE_DEVICE_MANAGEMENT_STATUS, Health))? as i32;
    if h == DiskHealthHealthy {
        Some(tr("Healthy", "正常"))
    } else if h == DiskHealthWarning {
        Some(tr("Warning", "警告"))
    } else if h == DiskHealthUnhealthy {
        Some(tr("Unhealthy", "异常"))
    } else {
        None
    }
}
pub fn disks() -> Rows {
    let mut out = vec![];
    for dev in Device::list(&GUID_DEVINTERFACE_DISK, 0) {
        let mut id = STORAGE_DEVICE_NUMBER::default();
        if unsafe { dev.query(IOCTL_STORAGE_GET_DEVICE_NUMBER, &(), &mut id) }
            != Some(size_of_val(&id))
        {
            continue;
        }
        let label = tr_format!("Disk {}", "磁盘 {}", id.DeviceNumber);
        let mut status = vec![];
        let mut io = None;
        if let Some(page) = nvme(&dev) {
            let k = u16::from_le_bytes([page[1], page[2]]);
            if (240..=415).contains(&k) {
                status.push(format!("{}°C", k - 273));
            }
            status.push(if page[0] == 0 {
                tr("No warnings", "无警告").into()
            } else {
                tr_format!("Warning {:02X}", "警告 {:02X}", page[0])
            });
            status.push(tr_format!("Wear {}%", "磨损 {}%", page[5]));
            let units = |i: usize| {
                u128::from_le_bytes(page[i..i + 16].try_into().unwrap()) as f64 * 512_000.
            };
            let read = units(offset_of!(NVME_HEALTH_INFO_LOG, DataUnitRead));
            let write = units(offset_of!(NVME_HEALTH_INFO_LOG, DataUnitWritten));
            if read > 0. || write > 0. {
                io = Some(format!("{} / {}", size(read), size(write)));
            }
        } else {
            if let Some(t) = temperature(&dev) {
                status.push(format!("{t}°C"));
            }
            if let Some(h) = health(&dev) {
                status.push(h.into());
            }
        }
        let model = dev.property(StorageDeviceProperty).and_then(|b| {
            let at = read32(&b, offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset))? as usize;
            let start = b.get(at..)?;
            let name = String::from_utf8_lossy(start.split(|&c| c == 0).next()?)
                .trim()
                .to_owned();
            (at > 0 && !name.is_empty()).then_some(name)
        });
        let mut rows = vec![(label, model.unwrap_or_else(|| "—".into()))];
        rows.push((
            tr("Temp / status", "温度 / 状态").into(),
            if status.is_empty() {
                tr("No readings", "暂无读数").into()
            } else {
                status.join(" · ")
            },
        ));
        if let Some(pair) = io {
            rows.push((tr("Total R / W", "累计读 / 写").into(), pair));
        }
        out.push((id.DeviceNumber, rows));
    }
    out.sort_by_key(|(id, _)| *id);
    out.into_iter().flat_map(|(_, rows)| rows).collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_or_missing_readings() {
        assert_eq!(capacity_ratio(u32::MAX, 10), None);
        assert_eq!(capacity_ratio(10, 0), None);
        assert_eq!(capacity_ratio(105, 100), Some(105.));
        assert!(log_payload(&[0; 560]).is_none());
        assert!(log_payload(&[0; 35]).is_none());
    }
    #[test]
    fn nvme_log_requires_a_complete_nonempty_page() {
        let mut buf = [0u8; 560];
        for (index, value) in [
            (2, ProtocolTypeNvme as u32),
            (3, NVMeDataTypeLogPage as u32),
            (6, 40),
            (7, 512),
        ] {
            buf[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert!(log_payload(&buf).is_none());
        buf[49] = 54;
        assert_eq!(log_payload(&buf), Some(&buf[48..]));
        assert!(log_payload(&buf[..559]).is_none());
        buf[24] = 39;
        assert!(log_payload(&buf).is_none());
    }
    #[test]
    #[ignore = "local hardware verification"]
    fn local_readings() {
        println!("{:?} {:?}", battery(), disks());
    }
}
