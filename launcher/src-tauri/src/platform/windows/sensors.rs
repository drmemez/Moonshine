//! The graphics card's power draw and temperature while the game runs, read
//! through NVML, which NVIDIA's driver installs in System32. Read-only:
//! nothing here sets a clock, a limit or a fan. Other cards, or a driver
//! without NVML, give no readings, and the session report shows none.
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

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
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
            if let Some(nvml) = Nvml::open() {
                while !flag.load(Ordering::Relaxed) {
                    thread::park_timeout(EVERY);
                    if flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let (watts, degrees) = nvml.read();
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
