use super::GpuTelemetry;
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::{Graphics::Dxgi::*, System::Performance::*};

struct Counters {
    query: isize,
    engine: isize,
    memory: isize,
    luid: String,
    info: GpuTelemetry,
}

impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

impl Counters {
    fn new() -> Option<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
            let adapter = factory.EnumAdapters1(0).ok()?.GetDesc1().ok()?;
            let luid = adapter.AdapterLuid;
            let mut query = 0;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut counters = Self {
                query,
                engine: 0,
                memory: 0,
                luid: format!("luid_0x{:08x}_0x{:08x}_", luid.HighPart, luid.LowPart),
                info: GpuTelemetry {
                    name: String::from_utf16_lossy(&adapter.Description)
                        .trim_end_matches('\0')
                        .to_owned(),
                    vram_total_mb: (adapter.DedicatedVideoMemory > 0)
                        .then_some((adapter.DedicatedVideoMemory >> 20) as u32),
                    ..Default::default()
                },
            };
            PdhAddEnglishCounterW(
                query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut counters.engine,
            );
            PdhAddEnglishCounterW(
                query,
                w!("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                0,
                &mut counters.memory,
            );
            PdhCollectQueryData(query);
            Some(counters)
        }
    }

    fn values(&self, counter: isize) -> Vec<(String, f64)> {
        if counter == 0 {
            return vec![];
        }
        unsafe {
            let (mut bytes, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            if bytes == 0 {
                return vec![];
            }
            // PDH places the names after the aligned array in the same buffer.
            let mut buf = vec![
                PDH_FMT_COUNTERVALUE_ITEM_W::default();
                (bytes as usize)
                    .div_ceil(std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())
            ];
            if PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                Some(buf.as_mut_ptr()),
            ) != 0
            {
                return vec![];
            }
            buf.iter()
                .take(count as usize)
                .filter_map(|item| {
                    if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                        return None;
                    }
                    let name = item.szName.to_string().ok()?.to_ascii_lowercase();
                    let (_, key) = name.split_once(&self.luid)?;
                    Some((key.to_owned(), item.FmtValue.Anonymous.doubleValue))
                })
                .collect()
        }
    }

    fn sample(&self) -> GpuTelemetry {
        let mut info = self.info.clone();
        if unsafe { PdhCollectQueryData(self.query) } == 0 {
            info.usage_pct = busiest_engine(self.values(self.engine));
            info.vram_used_mb = self
                .values(self.memory)
                .first()
                .map(|(_, v)| (*v / 1048576.) as u32);
        }
        info
    }
}

// Sum processes on the same engine, then take the busiest engine.
fn busiest_engine(values: Vec<(String, f64)>) -> Option<f32> {
    let mut engines = HashMap::new();
    for (key, pct) in values {
        *engines.entry(key).or_insert(0.) += pct;
    }
    engines
        .into_values()
        .reduce(f64::max)
        .map(|pct| pct.clamp(0., 100.) as f32)
}

pub fn gpu() -> Option<GpuTelemetry> {
    thread_local! {static GPU:Option<Counters>=Counters::new();}
    GPU.with(|gpu| gpu.as_ref().map(Counters::sample))
}

// Read optional hardware-monitor WMI providers off the sampling thread.
// ACPI thermal zones without a CPU label are not processor temperatures.
pub fn cpu_temperature() -> Option<f32> {
    use std::os::windows::process::CommandExt;
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        Once,
    };
    static START: Once = Once::new();
    static TEMP: AtomicU32 = AtomicU32::new(0);
    START.call_once(||{
        std::thread::spawn(|| loop{
            let temp=std::process::Command::new("powershell.exe")
                .creation_flags(0x08000000)
                .args(["-NoProfile","-NonInteractive","-Command",r#"
                foreach ($ns in 'root/LibreHardwareMonitor','root/OpenHardwareMonitor') {
                    $cpu = Get-CimInstance -Namespace $ns -ClassName Sensor -Filter "SensorType='Temperature'" -ErrorAction SilentlyContinue |
                        Where-Object { $_.Identifier -match 'cpu/' -or $_.Name -match '^CPU (Package|Core|Die)' } |
                        Sort-Object Value -Descending | Select-Object -First 1
                    if ($cpu) { [int]$cpu.Value; exit }
                }
                Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue |
                    Where-Object InstanceName -Match 'CPU' | Select-Object -First 1 | ForEach-Object { [int]($_.CurrentTemperature/10-273.15) }
                "#]).output().ok().and_then(|out|String::from_utf8(out.stdout).ok()?.trim().parse::<u32>().ok()).filter(|v|(5..125).contains(v));
            TEMP.store(temp.unwrap_or_default(),Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_secs(if temp.is_some(){10}else{180}));
        });
    });
    let value = TEMP.load(Ordering::Relaxed);
    (value > 0).then_some(value as f32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn aggregates_processes_without_adding_parallel_engines() {
        assert_eq!(
            super::busiest_engine(vec![
                ("3d".into(), 32.),
                ("3d".into(), 20.),
                ("video".into(), 45.)
            ]),
            Some(52.)
        );
        assert_eq!(super::busiest_engine(vec![]), None);
    }
}
