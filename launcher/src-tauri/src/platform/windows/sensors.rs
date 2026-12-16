//! The graphics card's power draw and temperature while the game runs. An
//! NVIDIA card is read through NVML, which its driver installs in System32,
//! for both. Any other card, or an NVIDIA driver without NVML, gives its
//! temperature through the Windows graphics kernel where the driver reports
//! one, and no power: the kernel gives that as a share of the card's limit,
//! not in watts. Read-only: nothing here sets a clock, a limit or a fan.
//!
//! The library is loaded on the sampling thread, never on the runner's, and
//! the runner waits for it only briefly, so a driver that hangs cannot hold
//! up the end of a session.

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{FreeLibrary, HMODULE, LUID};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{s, w};

use crate::session::GpuLog;

type Device = *mut c_void;
type Init = unsafe extern "C" fn() -> i32;
type ByIndex = unsafe extern "C" fn(u32, *mut Device) -> i32;
type Power = unsafe extern "C" fn(Device, *mut u32) -> i32;
type Temperature = unsafe extern "C" fn(Device, i32, *mut u32) -> i32;

const EVERY: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(1);
/// `NVML_TEMPERATURE_GPU`.
const CORE: i32 = 0;

struct Nvml {
    library: HMODULE,
    device: Device,
    power: Power,
    temperature: Temperature,
    shutdown: Init,
}

impl Nvml {
    fn open() -> Option<Self> {
        // SAFETY: System32 only, so no copy beside the launcher is picked up.
        let library = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        let found = (|| {
            // SAFETY: the signatures are NVML's own for these exports.
            unsafe {
                let init: Init = std::mem::transmute(GetProcAddress(library, s!("nvmlInit_v2"))?);
                let by_index: ByIndex = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetHandleByIndex_v2"))?);
                let power: Power = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetPowerUsage"))?);
                let temperature: Temperature = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetTemperature"))?);
                let shutdown: Init = std::mem::transmute(GetProcAddress(library, s!("nvmlShutdown"))?);
                if init() != 0 {
                    return None;
                }
                let mut device = std::ptr::null_mut();
                if by_index(0, &mut device) != 0 {
                    shutdown();
                    return None;
                }
                Some(Self { library, device, power, temperature, shutdown })
            }
        })();
        if found.is_none() {
            // SAFETY: loaded above and not used again.
            unsafe { let _ = FreeLibrary(library); }
        }
        found
    }

    fn read(&self) -> (Option<f64>, Option<f64>) {
        let (mut milliwatts, mut celsius) = (0u32, 0u32);
        // SAFETY: a device handle NVML gave, while it is initialised.
        let watts = (unsafe { (self.power)(self.device, &mut milliwatts) } == 0).then(|| f64::from(milliwatts) / 1000.0);
        let degrees = (unsafe { (self.temperature)(self.device, CORE, &mut celsius) } == 0).then(|| f64::from(celsius));
        (watts, degrees)
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: initialised in `open`; nothing reads after this.
        unsafe {
            (self.shutdown)();
            let _ = FreeLibrary(self.library);
        }
    }
}

/// `KMTQAITYPE_ADAPTERPERFDATA`.
const PERF_DATA: i32 = 62;

/// `D3DKMT_OPENADAPTERFROMLUID`.
#[repr(C)]
struct OpenFromLuid {
    luid: LUID,
    adapter: u32,
}

/// `D3DKMT_QUERYADAPTERINFO`.
#[repr(C)]
struct Query {
    adapter: u32,
    kind: i32,
    data: *mut c_void,
    size: u32,
}

/// `D3DKMT_ADAPTER_PERFDATA`, 64 bytes, read for the temperature in tenths
/// of a degree: the u32 at byte 56, 0 where the driver gives none.
#[repr(C, align(8))]
struct PerfData([u8; 64]);

const _: () = assert!(size_of::<PerfData>() == 64 && size_of::<OpenFromLuid>() == 12);

type Open = unsafe extern "system" fn(*mut OpenFromLuid) -> i32;
type QueryInfo = unsafe extern "system" fn(*const Query) -> i32;
type Close = unsafe extern "system" fn(*const u32) -> i32;

struct Kernel {
    library: HMODULE,
    adapter: u32,
    query: QueryInfo,
    close: Close,
}

impl Kernel {
    /// The card with this LUID, if its driver answers a first read.
    fn open(luid: LUID) -> Option<Self> {
        // SAFETY: System32 only.
        let library = unsafe { LoadLibraryExW(w!("gdi32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        let found = (|| {
            // SAFETY: the signatures are those of d3dkmthk.h for these exports.
            unsafe {
                let open: Open = std::mem::transmute(GetProcAddress(library, s!("D3DKMTOpenAdapterFromLuid"))?);
                let query: QueryInfo = std::mem::transmute(GetProcAddress(library, s!("D3DKMTQueryAdapterInfo"))?);
                let close: Close = std::mem::transmute(GetProcAddress(library, s!("D3DKMTCloseAdapter"))?);
                let mut request = OpenFromLuid { luid, adapter: 0 };
                if open(&mut request) != 0 {
                    return None;
                }
                Some(Self { library, adapter: request.adapter, query, close })
            }
        })();
        let Some(kernel) = found else {
            // SAFETY: loaded above and not used again.
            unsafe { let _ = FreeLibrary(library); }
            return None;
        };
        kernel.celsius().is_some().then_some(kernel)
    }

    fn celsius(&self) -> Option<f64> {
        let mut data = PerfData([0; 64]);
        let request = Query {
            adapter: self.adapter,
            kind: PERF_DATA,
            data: (&raw mut data).cast(),
            size: size_of::<PerfData>() as u32,
        };
        // SAFETY: an open adapter handle and a buffer of the stated size.
        if unsafe { (self.query)(&request) } != 0 {
            return None;
        }
        celsius(u32::from_ne_bytes([data.0[56], data.0[57], data.0[58], data.0[59]]))
    }
}

impl Drop for Kernel {
    fn drop(&mut self) {
        // SAFETY: opened in `open`; nothing reads after this.
        unsafe {
            (self.close)(&self.adapter);
            let _ = FreeLibrary(self.library);
        }
    }
}

/// A driver's report in tenths of a degree; none for 0 (no sensor) or a
/// figure no card survives.
fn celsius(tenths: u32) -> Option<f64> {
    (tenths > 0 && tenths < 1500).then(|| f64::from(tenths) / 10.0)
}

enum Source {
    Nvml(Nvml),
    Kernel(Kernel),
}

impl Source {
    /// The card the game renders on: through NVML on NVIDIA, else the kernel.
    fn open() -> Option<Self> {
        let (_, card) = super::hardware::preferred_adapter()?;
        let nvml = if card.VendorId == 0x10de { Nvml::open() } else { None };
        nvml.map(Self::Nvml).or_else(|| Kernel::open(card.AdapterLuid).map(Self::Kernel))
    }

    fn read(&self) -> (Option<f64>, Option<f64>) {
        match self {
            Self::Nvml(nvml) => nvml.read(),
            Self::Kernel(kernel) => (None, kernel.celsius()),
        }
    }
}

pub(crate) struct Sampler {
    stop: Arc<AtomicBool>,
    thread: thread::Thread,
    done: mpsc::Receiver<GpuLog>,
}

/// Starts reading every two seconds until [`Sampler::finish`].
pub(crate) fn start() -> Sampler {
    let stop = Arc::new(AtomicBool::new(false));
    let (send, done) = mpsc::sync_channel(1);
    let flag = stop.clone();
    let handle = thread::Builder::new()
        .name("gpu sensors".into())
        .spawn(move || {
            let mut log = GpuLog::default();
            if let Some(source) = Source::open() {
                while !flag.load(Ordering::Relaxed) {
                    thread::park_timeout(EVERY);
                    if flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let (watts, degrees) = source.read();
                    log.add(watts, degrees);
                }
            }
            let _ = send.send(log);
        });
    // Without a thread nothing is read, and the sender is gone, so `finish`
    // returns at once.
    let thread = handle.map_or_else(|_| thread::current(), |handle| handle.thread().clone());
    Sampler { stop, thread, done }
}

impl Sampler {
    /// What was read, or nothing if the thread is not back within a second.
    pub(crate) fn finish(&self) -> GpuLog {
        self.halt();
        self.done.recv_timeout(PATIENCE).unwrap_or_default()
    }

    fn halt(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.thread.unpark();
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.halt();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kernel_temperature_in_tenths_reads_as_degrees() {
        assert_eq!(celsius(0), None);
        assert_eq!(celsius(303), Some(30.3));
        assert_eq!(celsius(1499), Some(149.9));
        assert_eq!(celsius(1500), None);
    }

    /// The kernel's reading of this PC's card: `cargo test -- --ignored kernel`.
    #[test]
    #[ignore = "reads this PC's graphics card"]
    fn kernel_reads_this_card() {
        let (_, card) = super::super::hardware::preferred_adapter().expect("a hardware adapter");
        let degrees = Kernel::open(card.AdapterLuid).and_then(|kernel| kernel.celsius());
        println!("{degrees:?} C");
        assert!(degrees.is_some_and(|c| c > 10.0 && c < 110.0));
    }

    /// Reads this PC's card for a few seconds: `cargo test -- --ignored sensors`.
    #[test]
    #[ignore = "needs an NVIDIA card"]
    fn sensors_read_this_card() {
        let nvml = Nvml::open().expect("NVML");
        let (watts, degrees) = nvml.read();
        println!("{watts:?} W, {degrees:?} C");
        assert!(watts.is_some_and(|w| w > 1.0 && w < 1000.0));
        assert!(degrees.is_some_and(|c| c > 10.0 && c < 110.0));
        let sampler = start();
        thread::sleep(Duration::from_millis(4500));
        let log = sampler.finish();
        let dir = tempfile::tempdir().unwrap();
        crate::session::save_gpu(dir.path(), &log);
        println!("{}", std::fs::read_to_string(dir.path().join("session-gpu.json")).unwrap());
    }
}
