//! Processor, memory, disks, network traffic. Read only while something shows them.
use std::time::Instant;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub letter: char,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    pub gpu: Option<f32>,
    pub vram: Option<u64>,
    pub engine: String,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub gpu: f32,
    pub exe: String,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Default)]
pub struct Sampler {
    gpu: Option<GpuQuery>,
    cpu: (u64, u64),
    net: Option<(u64, u64, Instant)>,
    /// Idle time and clock of each drive, by its number.
    drives: std::collections::HashMap<u32, (i64, i64)>,
    per_process: std::collections::HashMap<u32, u64>,
    process_total: u64,
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
    }
    // Kernel time includes idle time.
    (ft(i), ft(k) + ft(u))
}

impl Sampler {
    pub fn sample(&mut self) -> Stats {
        self.sample_with_gpu(true)
    }
    pub fn sample_with_gpu(&mut self, show_gpu: bool) -> Stats {
        let (idle, total) = cpu_times();
        let (di, dt) = (idle.saturating_sub(self.cpu.0), total.saturating_sub(self.cpu.1));
        let first = self.cpu.1 == 0;
        self.cpu = (idle, total);
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        let (rx, tx) = traffic();
        let now = Instant::now();
        let (mut down, mut up) = (0.0, 0.0);
        if let Some((r0, t0, at)) = self.net {
            let s = (now - at).as_secs_f64().max(0.001);
            (down, up) = (rx.saturating_sub(r0) as f64 / s, tx.saturating_sub(t0) as f64 / s);
        }
        self.net = Some((rx, tx, now));
        let mut disks = disks();
        self.activity(&mut disks);
        if !show_gpu {
            self.gpu = None;
        } else if self.gpu.is_none() {
            self.gpu = GpuQuery::open();
        }
        let (gpu, vram, engine) = self.gpu.as_mut().map(GpuQuery::sample).unwrap_or_default();
        Stats { gpu, vram, engine, cpu: if first || dt == 0 { 0.0 } else { 1.0 - di as f32 / dt as f32 }, mem_used: m.ullTotalPhys - m.ullAvailPhys, mem_total: m.ullTotalPhys, disks, down, up }
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = std::collections::HashMap::new();
        for d in disks {
            let Some(n) = drive(d.letter) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    pub fn gpu_top(&self, n: usize) -> Vec<Process> {
        self.gpu.as_ref().map(|q| rank_gpu(&q.samples, n, crate::util::process_path)).unwrap_or_default()
    }
    /// The hungriest programs, processes of one program added together.
    pub fn top(&mut self, n: usize, by_memory: bool) -> Vec<Process> {
        let mut out: Vec<Process> = vec![];
        let mut seen = std::collections::HashMap::new();
        let (_, total) = cpu_times();
        let dt = total.saturating_sub(self.process_total).max(1);
        unsafe {
            let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(s, &mut e).is_ok();
            while more {
                let pid = e.th32ProcessID;
                if let Some(p) = (pid > 4).then(|| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()).flatten() {
                    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
                    let _ = GetProcessMemoryInfo(p, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32);
                    let (mut a, mut b, mut k, mut u) = Default::default();
                    let _ = GetProcessTimes(p, &mut a, &mut b, &mut k, &mut u);
                    let (mut buf, mut len) = ([0u16; 1024], 1024u32);
                    let exe = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).map(|_| String::from_utf16_lossy(&buf[..len as usize])).unwrap_or_default();
                    let _ = CloseHandle(p);
                    let used = ft(k) + ft(u);
                    let cpu = self.per_process.get(&pid).map_or(0.0, |old| used.saturating_sub(*old) as f32 / dt as f32);
                    seen.insert(pid, used);
                    if !exe.is_empty() {
                        match out.iter_mut().find(|o| o.exe == exe) {
                            Some(o) => {
                                o.cpu += cpu;
                                o.memory += c.PrivateUsage as u64;
                            }
                            None => out.push(Process { exe, cpu, gpu: 0., memory: c.PrivateUsage as u64 }),
                        }
                    }
                }
                more = Process32NextW(s, &mut e).is_ok();
            }
            let _ = CloseHandle(s);
        }
        self.per_process = seen;
        self.process_total = total;
        if by_memory {
            out.sort_by_key(|p| std::cmp::Reverse(p.memory));
        } else {
            out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        }
        out.truncate(n);
        out
    }
}

fn traffic() -> (u64, u64) {
    unsafe {
        // Only the interface that leads to the internet; virtual ones would count twice.
        let mut i = 0u32;
        if GetBestInterface(u32::from_le_bytes([1, 1, 1, 1]), &mut i) != 0 {
            return (0, 0);
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return (0, 0);
        }
        (row.InOctets, row.OutOctets)
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (idle, time) = (now.0 - was.0, now.1 - was.1);
    if time <= 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive a letter is on. A volume over several drives has none.
fn drive(letter: char) -> Option<u32> {
    ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

/// The letters of the disks that are built in, or behave like it.
pub(crate) fn fixed() -> Vec<char> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    let letters = (0..26u32).filter(|i| mask & (1 << i) != 0).map(|i| (b'A' + i as u8) as char);
    letters.filter(|l| unsafe { GetDriveTypeW(&HSTRING::from(format!("{l}:\\"))) == FIXED }).collect()
}
pub fn disks() -> Vec<Disk> {
    fixed()
        .into_iter()
        .filter_map(|letter| unsafe {
            let root = HSTRING::from(format!("{letter}:\\"));
            let (mut free, mut total) = (0u64, 0u64);
            GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).ok()?;
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
            (total > 0).then(|| Disk { letter, label: crate::util::text(&b), free, total, busy: 0.0 })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
}

use windows::Win32::System::Performance::*;

#[derive(Default)]
struct GpuQuery {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    dedicated: PDH_HCOUNTER,
    ready: bool,
    samples: Vec<(String, f64)>,
}
impl Drop for GpuQuery {
    fn drop(&mut self) {
        if !self.query.is_invalid() {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
impl GpuQuery {
    fn open() -> Option<Self> {
        let mut q = Self::default();
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q.query) != 0 || PdhAddEnglishCounterW(q.query, w!("\\GPU Engine(*)\\Utilization Percentage"), 0, &mut q.engines) != 0 {
                return None;
            }
            PdhAddEnglishCounterW(q.query, w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), 0, &mut q.dedicated);
        }
        Some(q)
    }
    fn sample(&mut self) -> (Option<f32>, Option<u64>, String) {
        self.samples.clear();
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            self.ready = false;
            return Default::default();
        }
        if !std::mem::replace(&mut self.ready, true) {
            return Default::default();
        }
        self.samples = values(self.engines);
        let Some((engine, load)) = busiest(&self.samples) else { return Default::default() };
        let (adapter, kind) = engine.split_once("_eng_").unwrap_or_default();
        let name = kind.split_once("_engtype_").map(|(_, s)| s).unwrap_or_default();
        let mem = values(self.dedicated).into_iter().find(|(key, _)| key.eq_ignore_ascii_case(adapter)).map(|(_, n)| n as u64);
        (Some(load), mem, name.to_string())
    }
}
fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let mut out = vec![];
    if counter.is_invalid() {
        return out;
    }
    unsafe {
        let (mut bytes, mut n) = (0, 0);
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, None) != PDH_MORE_DATA || bytes > 16 * 1024 * 1024 {
            return out;
        }
        let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())];
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut n, Some(buf.as_mut_ptr())) == 0 {
            for item in buf.iter().take(n as usize) {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let value = item.FmtValue.Anonymous.doubleValue;
                if value.is_finite() && value >= 0.0 {
                    if let Ok(key) = item.szName.to_string() {
                        out.push((key, value));
                    }
                }
            }
        }
    }
    out
}
/// Sum processes sharing one physical engine before picking the busiest engine.
fn busiest(samples: &[(String, f64)]) -> Option<(String, f32)> {
    let mut engines = std::collections::BTreeMap::new();
    for (key, percent) in samples {
        let Some(pos) = key.find("luid_") else { continue };
        let engine = key[pos..].split('#').next()?;
        *engines.entry(engine.to_string()).or_insert(0.0f64) += percent;
    }
    engines.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, n)| (k, (n / 100.).min(1.) as f32))
}
#[test]
fn gpu_groups_processes_but_keeps_engines_separate() {
    let samples = vec![("pid_1_luid_a_phys_0_eng_0_engtype_3D".into(), 23.), ("pid_2_luid_a_phys_0_eng_0_engtype_3D".into(), 31.), ("pid_1_luid_a_phys_0_eng_1_engtype_Copy".into(), 49.)];
    assert_eq!(busiest(&samples).unwrap().1, 0.54);
    assert!(busiest(&[]).is_none());
}

/// Combine processes belonging to the same application on each physical engine.
/// Engines run concurrently, so the busiest one represents that application's load.
fn rank_gpu(samples: &[(String, f64)], n: usize, mut resolve: impl FnMut(u32) -> Option<String>) -> Vec<Process> {
    let mut paths = std::collections::HashMap::new();
    let mut apps = std::collections::BTreeMap::new();
    for (instance, value) in samples {
        if *value <= 0.0 {
            continue;
        }
        let Some((pid, engine)) = instance.strip_prefix("pid_").and_then(|s| s.split_once("_luid_")) else { continue };
        let Ok(pid) = pid.parse::<u32>() else { continue };
        let Some(path) = paths.entry(pid).or_insert_with(|| resolve(pid)).as_ref() else { continue };
        let engine = engine.split('#').next().unwrap_or(engine);
        let loads = apps.entry(path.clone()).or_insert_with(std::collections::BTreeMap::new);
        *loads.entry(engine).or_insert(0.0f64) += value;
    }
    let mut result: Vec<_> = apps.into_iter().map(|(exe, loads)| Process { exe, gpu: (loads.into_values().fold(0., f64::max) / 100.).min(1.) as f32, cpu: 0., memory: 0 }).collect();
    result.sort_by(|a, b| b.gpu.total_cmp(&a.gpu));
    result.truncate(n);
    result
}

#[test]
fn ranks_gpu_apps_without_adding_parallel_engines() {
    let entries =
        vec![("pid_1_luid_a_eng_0".into(), 22.), ("pid_2_luid_a_eng_0".into(), 23.), ("pid_1_luid_a_eng_1".into(), 34.), ("pid_3_luid_a_eng_0".into(), 38.), ("pid_4_luid_a_eng_0".into(), 50.)];
    let apps = rank_gpu(&entries, 6, |id| match id {
        1 | 2 => Some("game".into()),
        3 => Some("editor".into()),
        _ => None,
    });
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].exe, "game");
    assert_eq!(apps[0].gpu, 0.45);
    assert_eq!(apps[1].gpu, 0.38);
}
