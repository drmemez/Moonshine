//! The graphics card's temperature and power draw for the performance
//! panel, read through NVML (NVIDIA's driver installs it in System32) on a
//! thread of their own: once a second while the panel asks, and not at all
//! once it has stopped asking. Read-only: nothing here sets a clock, a
//! limit or a fan. Shown only when the game runs on an NVIDIA card and NVML
//! sees exactly one, so a figure is never another card's.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(1);
/// The panel asks four times a second; this long without a request, the
/// thread sleeps until the next.
const IDLE: Duration = Duration::from_secs(3);
const NONE: u32 = u32::MAX;

static CELSIUS: AtomicU32 = AtomicU32::new(NONE);
static MILLIWATTS: AtomicU32 = AtomicU32::new(NONE);
/// Milliseconds after [`epoch`] of the panel's last request.
static ASKED: AtomicU64 = AtomicU64::new(0);
/// Set by the thread just before it sleeps without a timeout.
static ASLEEP: AtomicBool = AtomicBool::new(false);
static WORKER: OnceLock<Option<Thread>> = OnceLock::new();

fn epoch() -> Instant {
    static START: OnceLock<Instant> = OnceLock::new();
    *START.get_or_init(Instant::now)
}

fn now_ms() -> u64 {
    epoch().elapsed().as_millis() as u64
}

/// The latest temperature (°C) and power draw (W), either missing where the
/// driver gives none. Starts the reading thread the first time.
pub(super) fn reading() -> (Option<u32>, Option<f32>) {
    ASKED.store(now_ms(), Ordering::Relaxed);
    if let Some(worker) = WORKER.get_or_init(start)
        && ASLEEP.swap(false, Ordering::AcqRel)
    {
        worker.unpark();
    }
    let celsius = Some(CELSIUS.load(Ordering::Relaxed)).filter(|&c| c != NONE);
    let watts = Some(MILLIWATTS.load(Ordering::Relaxed)).filter(|&w| w != NONE).map(|w| w as f32 / 1000.0);
    (celsius, watts)
}

/// The panel's row value: "62 C  215 W", or what of it there is.
pub(super) fn value(celsius: Option<u32>, watts: Option<f32>) -> Option<String> {
    match (celsius, watts) {
        (Some(c), Some(w)) => Some(format!("{c} C  {w:.0} W")),
        (Some(c), None) => Some(format!("{c} C")),
        (None, Some(w)) => Some(format!("{w:.0} W")),
        (None, None) => None,
    }
}

/// Hot enough to show in the warning colour. NVIDIA's cards start holding
/// their clocks back in the high 80s.
pub(super) fn hot(celsius: u32) -> bool {
    celsius >= 85
}

fn start() -> Option<Thread> {
    if !larp_shader::emit::host_nvidia() {
        return None;
    }
    thread::Builder::new()
        .name("gpu sensors".into())
        .spawn(run)
        .ok()
        .map(|handle| handle.thread().clone())
}

fn run() {
    let Some(nvml) = nvml::Nvml::open() else {
        tracing::info!("performance overlay: no NVML, so no card temperature or power");
        return;
    };
    loop {
        if now_ms().saturating_sub(ASKED.load(Ordering::Relaxed)) > IDLE.as_millis() as u64 {
            CELSIUS.store(NONE, Ordering::Relaxed);
            MILLIWATTS.store(NONE, Ordering::Relaxed);
            ASLEEP.store(true, Ordering::Release);
            // A request between the check and here unparks first, and the
            // park returns at once.
            thread::park();
            continue;
        }
        let (celsius, milliwatts) = nvml.read();
        CELSIUS.store(celsius.unwrap_or(NONE), Ordering::Relaxed);
        MILLIWATTS.store(milliwatts.unwrap_or(NONE), Ordering::Relaxed);
        thread::park_timeout(EVERY);
    }
}

#[cfg(windows)]
mod nvml {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{s, w};

    type Device = *mut c_void;
    type Init = unsafe extern "C" fn() -> i32;
    type Count = unsafe extern "C" fn(*mut u32) -> i32;
    type ByIndex = unsafe extern "C" fn(u32, *mut Device) -> i32;
    type Power = unsafe extern "C" fn(Device, *mut u32) -> i32;
    type Temperature = unsafe extern "C" fn(Device, i32, *mut u32) -> i32;

    /// `NVML_TEMPERATURE_GPU`.
    const CORE: i32 = 0;

    pub(super) struct Nvml {
        library: HMODULE,
        device: Device,
        power: Power,
        temperature: Temperature,
        shutdown: Init,
    }

    impl Nvml {
        pub(super) fn open() -> Option<Self> {
            // SAFETY: System32 only, so no copy beside the game is picked up.
            let library = unsafe { LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
            let found = (|| {
                // SAFETY: the signatures are NVML's own for these exports.
                unsafe {
                    let init: Init = std::mem::transmute(GetProcAddress(library, s!("nvmlInit_v2"))?);
                    let count: Count = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetCount_v2"))?);
                    let by_index: ByIndex = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetHandleByIndex_v2"))?);
                    let power: Power = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetPowerUsage"))?);
                    let temperature: Temperature = std::mem::transmute(GetProcAddress(library, s!("nvmlDeviceGetTemperature"))?);
                    let shutdown: Init = std::mem::transmute(GetProcAddress(library, s!("nvmlShutdown"))?);
                    if init() != 0 {
                        return None;
                    }
                    let mut cards = 0u32;
                    let mut device = std::ptr::null_mut();
                    if count(&mut cards) != 0 || cards != 1 || by_index(0, &mut device) != 0 {
                        shutdown();
                        return None;
                    }
                    Some(Self { library, device, power, temperature, shutdown })
                }
            })();
            if found.is_none() {
                // SAFETY: loaded above and not used again.
                unsafe {
                    let _ = FreeLibrary(library);
                }
            }
            found
        }

        /// The core temperature in °C and the board's power in milliwatts.
        pub(super) fn read(&self) -> (Option<u32>, Option<u32>) {
            let (mut celsius, mut milliwatts) = (0u32, 0u32);
            // SAFETY: a device handle NVML gave, while it is initialised.
            let celsius = (unsafe { (self.temperature)(self.device, CORE, &mut celsius) } == 0).then_some(celsius);
            let milliwatts = (unsafe { (self.power)(self.device, &mut milliwatts) } == 0).then_some(milliwatts);
            (celsius, milliwatts)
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
}

#[cfg(not(windows))]
mod nvml {
    pub(super) struct Nvml;

    impl Nvml {
        pub(super) fn open() -> Option<Self> {
            None
        }

        pub(super) fn read(&self) -> (Option<u32>, Option<u32>) {
            (None, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_shows_what_the_driver_gives_and_fits_the_panel() {
        assert_eq!(value(Some(62), Some(215.4)).as_deref(), Some("62 C  215 W"));
        assert_eq!(value(Some(62), None).as_deref(), Some("62 C"));
        assert_eq!(value(None, Some(9.6)).as_deref(), Some("10 W"));
        assert_eq!(value(None, None), None);
        let widest = value(Some(105), Some(1200.0)).unwrap();
        assert!("GPU temp".len() + 1 + widest.len() <= 30, "{widest}");
        assert!(!hot(84) && hot(85));
    }

    /// Run by hand on an NVIDIA PC: `cargo test -p larp-gpu --lib reads_this_card -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reads_this_card() {
        let nvml = nvml::Nvml::open().expect("NVML with one NVIDIA card");
        let (celsius, milliwatts) = nvml.read();
        println!("{celsius:?} C, {milliwatts:?} mW");
        assert!(celsius.is_some_and(|c| (10..110).contains(&c)));
    }
}
