//! One shared sampler for CPU, memory, power and network. Reads happen at most once
//! per second, and only while a widget that shows them is on screen.
use std::{cell::RefCell, collections::VecDeque, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::FILETIME,
    NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2},
    System::{Power::*, SystemInformation::*, Threading::GetSystemTimes},
};

pub const SPAN: usize = 60;
#[derive(Default, Clone)]
pub struct Vitals {
    at: i64,
    last_cpu: Option<(u64, u64)>,
    last_net: Option<(u64, u64)>,
    frame: i64,
    /// Distance covered by the pup. It grows with processor load.
    pub stride: f64,
    pub cpu: f32,
    pub cpu_log: VecDeque<f32>,
    pub ram: f32,
    pub ram_used: f64,
    pub ram_total: f64,
    pub ram_log: VecDeque<f32>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
    pub down_log: VecDeque<f32>,
    pub up_log: VecDeque<f32>,
    pub battery: Option<f32>,
    pub plugged: bool,
    pub charging: bool,
    /// Seconds of battery left, when Windows knows.
    pub left: Option<u32>,
}
fn push(log: &mut VecDeque<f32>, v: f32) {
    log.push_back(v);
    while log.len() > SPAN {
        log.pop_front();
    }
}
thread_local! { static NOW: RefCell<Vitals> = RefCell::new(Vitals::default()); }
pub fn get<R>(f: impl FnOnce(&Vitals) -> R) -> R {
    NOW.with_borrow(f)
}
#[cfg(test)]
pub fn set(v: Vitals) {
    NOW.set(v)
}
/// Advance to `ms`. Cheap when called many times per second.
pub fn sample(ms: i64) {
    NOW.with_borrow_mut(|v| {
        let dt = (ms - v.frame).clamp(0, 200) as f64 / 1000.;
        v.frame = ms;
        v.stride += dt * (0.45 + 0.027 * v.cpu as f64);
        let gap = ms - v.at;
        if (0..1000).contains(&gap) {
            return;
        }
        v.at = ms;
        unsafe {
            v.read(gap);
        }
    });
}
impl Vitals {
    unsafe fn read(&mut self, gap: i64) {
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            let n = |v: FILETIME| ((v.dwHighDateTime as u64) << 32) | v.dwLowDateTime as u64;
            let (total, idle) = (n(kernel) + n(user), n(idle));
            if let Some((before, rest)) = self.last_cpu {
                let dt = total.saturating_sub(before);
                if dt > 0 {
                    self.cpu =
                        100. * (1. - idle.saturating_sub(rest) as f32 / dt as f32).clamp(0., 1.);
                    push(&mut self.cpu_log, self.cpu);
                }
            }
            self.last_cpu = Some((total, idle));
        }
        let mut m = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut m) != 0 {
            self.ram = m.dwMemoryLoad as f32;
            self.ram_total = m.ullTotalPhys as f64 / 1073741824.;
            self.ram_used = (m.ullTotalPhys - m.ullAvailPhys) as f64 / 1073741824.;
            push(&mut self.ram_log, self.ram);
        }
        let mut b = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut b) != 0 {
            self.battery = (b.BatteryLifePercent <= 100).then_some(b.BatteryLifePercent as f32);
            self.plugged = b.ACLineStatus == 1;
            self.charging = b.BatteryFlag != 255 && b.BatteryFlag & 8 != 0;
            self.left = (b.BatteryLifeTime != u32::MAX).then_some(b.BatteryLifeTime);
        }
        // Count physical adapters only. Virtual ones repeat the same traffic.
        let mut table: *mut MIB_IF_TABLE2 = null_mut();
        if GetIfTable2(&mut table) == 0 && !table.is_null() {
            let first = (&raw const (*table).Table).cast();
            let rows: &[windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2] =
                std::slice::from_raw_parts(first, (*table).NumEntries as usize);
            let (mut down, mut up) = (0u64, 0u64);
            for r in rows {
                if r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus == 1 {
                    down += r.InOctets;
                    up += r.OutOctets;
                }
            }
            FreeMibTable(table.cast());
            if let Some((d, u)) = self.last_net {
                let s = (gap as f64 / 1000.).max(0.5);
                // A long gap would average away anything worth showing.
                if s < 10. {
                    self.down = down.saturating_sub(d) as f64 / s;
                    self.up = up.saturating_sub(u) as f64 / s;
                    push(&mut self.down_log, self.down as f32);
                    push(&mut self.up_log, self.up as f32);
                }
            }
            self.last_net = Some((down, up));
        }
    }
}
pub fn rate(v: f64) -> (String, &'static str) {
    let k = v / 1024.;
    if k < 1000. {
        (format!("{k:.0}"), "KB/s")
    } else if k < 10240. {
        (format!("{:.1}", k / 1024.), "MB/s")
    } else {
        (format!("{:.0}", k / 1024.), "MB/s")
    }
}
