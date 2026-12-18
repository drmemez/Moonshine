//! `LARP_ANTILAG2=1`: AMD Anti-Lag 2, the Radeon driver's counterpart of
//! Reflex ([`crate::reflex`]). The driver holds the title's update thread
//! before a game tick until the card can take the frame that tick makes,
//! so the tick reads the pads and the mouse as late as it can.
//!
//! The calls are those of AMD's Anti-Lag 2 SDK (MIT), made here over the
//! driver's extension interface: `AmdExtD3DCreateInterface` in
//! `amdxc64.dll`, which AMD's Direct3D 12 driver has loaded once the host
//! device is made, asked for `IAmdExtAntiLagApi` on that device. Its one
//! method, `UpdateAntiLagState`, takes the mode (an `APIData_v1`) when it
//! changes, and null once a frame to sleep. The sleep stands where
//! Reflex's does, before the tick ([`crate::reflex::tick_begin`]), and the
//! frame queue limit ([`crate::framequeue`]) stands aside while it runs.
//!
//! Off while frame generation runs: its generators pace frames their own
//! way, and AMD's needs markers this layer does not give. The driver needs
//! Adrenalin 24.7.1 or newer and an RX 5000 or newer card; where it has no
//! Anti-Lag 2 the interface is not made and the frame queue limit acts.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use windows::core::{GUID, HRESULT, Interface};

/// `IAmdExtAntiLagApi`.
const IID_ANTI_LAG: GUID = GUID::from_values(0x4408_5fbe, 0xe839, 0x40c5, [0xbf, 0x38, 0x0e, 0xbc, 0x5a, 0xb4, 0xd0, 0xa6]);

/// `UpdateAntiLagState`'s modes.
const ENABLED: u32 = 1;
const DISABLED: u32 = 2;

/// `APIData_v1`.
#[repr(C)]
struct Data {
    size: u32,
    version: u32,
    mode: u32,
    control: *const u8,
    control_length: u32,
    /// The driver's own frame limit, 0 for none: the layer's caps limit.
    max_fps: u32,
}
const _: () = assert!(size_of::<Data>() == 32);

/// `IAmdExtAntiLagApi`'s table: `IUnknown`'s three, then its one.
#[repr(C)]
struct Table {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    update: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
}

type Create = unsafe extern "C" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT;

/// The driver's interface; it lives as long as the host device, the process.
struct Api(*mut c_void);
// SAFETY: the driver's object, called only from the title's update thread
// (its ticks); other threads read only atomics and the OnceLock.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

impl Api {
    fn update(&self, data: Option<&mut Data>) -> HRESULT {
        // SAFETY: a live interface of the table above, and a structure of the
        // size and version it names, or null for the sleep.
        unsafe {
            let table = &**self.0.cast::<*const Table>();
            (table.update)(self.0, data.map_or(std::ptr::null_mut(), |d| (d as *mut Data).cast()))
        }
    }

    fn mode(&self, on: bool) -> HRESULT {
        let mut data = Data {
            size: size_of::<Data>() as u32,
            version: 1,
            mode: if on { ENABLED } else { DISABLED },
            control: std::ptr::null(),
            control_length: 0,
            max_fps: 0,
        };
        self.update(Some(&mut data))
    }
}

/// Whether the launcher asked for it (`LARP_ANTILAG2=1`).
fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("LARP_ANTILAG2").is_ok_and(|v| v.trim() == "1"))
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
/// Whether the driver has the mode on now.
static ON: AtomicBool = AtomicBool::new(false);
/// Since the last line: sleeps, their microseconds and the longest, calls refused.
static SLEEPS: AtomicU64 = AtomicU64::new(0);
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
static LONGEST_US: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);

fn load() -> Result<Api, String> {
    let host = crate::host::host().ok_or("no host device")?;
    if crate::vendor::policy().vendor != crate::vendor::Vendor::Amd {
        return Err("it needs an AMD Radeon card".into());
    }
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    // SAFETY: a terminated name; a module the driver loaded stays loaded.
    let module = unsafe { GetModuleHandleA(c"amdxc64.dll".as_ptr().cast()) };
    if module.is_null() {
        return Err("AMD's Direct3D 12 driver (amdxc64.dll) is not loaded".into());
    }
    // SAFETY: a loaded module and a terminated name.
    let create = unsafe { GetProcAddress(module, c"AmdExtD3DCreateInterface".as_ptr().cast()) }
        .ok_or("the driver has no AmdExtD3DCreateInterface: update it to Adrenalin 24.7.1 or newer")?;
    // SAFETY: the driver's export, with the signature of AMD's SDK.
    let create = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create) };
    let mut api = std::ptr::null_mut();
    // SAFETY: the live host device, the interface's id and a pointer to fill.
    let made = unsafe { create(host.device.as_raw(), &IID_ANTI_LAG, &mut api) };
    if made.is_err() || api.is_null() {
        return Err(format!(
            "the driver offers no Anti-Lag 2 on this card ({:#010x}): it needs an RX 5000 or newer and Adrenalin 24.7.1 or newer",
            made.0 as u32
        ));
    }
    let api = Api(api);
    let off = api.mode(false);
    if off.is_err() {
        return Err(format!("the driver refused its first mode ({:#010x})", off.0 as u32));
    }
    Ok(api)
}

fn generating() -> bool {
    crate::dlssfg::generated_each() > 0 || crate::xefg::on()
}

/// Before the title's game tick, where Reflex is not running: the driver's
/// sleep. False where Anti-Lag 2 is not running, so the frame queue limit
/// acts instead.
pub(crate) fn tick_begin() -> bool {
    if !wanted() {
        return false;
    }
    let api = match API.get_or_init(|| {
        let api = load();
        match &api {
            Ok(_) => tracing::info!("Anti-Lag 2: on; the update thread waits before each game tick for as long as the driver says"),
            Err(why) => tracing::info!("Anti-Lag 2: not available: {why}; the frame queue limit acts instead"),
        }
        api
    }) {
        Ok(api) => api,
        Err(_) => return false,
    };
    let on = !generating();
    if ON.load(Relaxed) != on {
        if api.mode(on).is_err() {
            REFUSED.fetch_add(1, Relaxed);
            return false;
        }
        ON.store(on, Relaxed);
        if !on {
            tracing::info!("Anti-Lag 2: off while frame generation runs");
        }
    }
    if !on {
        return false;
    }
    let _zone = larp_tracy::zone!("Anti-Lag 2: the driver's sleep before the game tick");
    let before = Instant::now();
    if api.update(None).is_err() {
        REFUSED.fetch_add(1, Relaxed);
    }
    let slept = before.elapsed().as_micros() as u64;
    crate::host::note_hitch_us(crate::host::HITCH_REFLEX, slept);
    SLEEPS.fetch_add(1, Relaxed);
    SLEPT_US.fetch_add(slept, Relaxed);
    LONGEST_US.fetch_max(slept, Relaxed);
    true
}

/// For the settings menu: why it does not run, where it was asked for.
pub fn status() -> String {
    match API.get() {
        Some(Err(why)) => format!("Anti-Lag 2 is not running: {why}."),
        Some(Ok(_)) if ON.load(Relaxed) => "AMD Anti-Lag 2 runs in its place.".into(),
        _ => String::new(),
    }
}

/// The log's line of what was counted since the last, while it runs.
pub(crate) fn line() {
    if !ON.load(Relaxed) {
        return;
    }
    let sleeps = SLEEPS.swap(0, Relaxed);
    tracing::debug!(
        "Anti-Lag 2 since the last line: {} sleeps before a game tick, {:.1} ms on average, the longest {:.1} ms; calls refused {}",
        sleeps,
        SLEPT_US.swap(0, Relaxed) as f64 / 1e3 / sleeps.max(1) as f64,
        LONGEST_US.swap(0, Relaxed) as f64 / 1e3,
        REFUSED.swap(0, Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mode_structure_is_the_sdks() {
        assert_eq!(std::mem::offset_of!(Data, mode), 8);
        assert_eq!(std::mem::offset_of!(Data, control), 16);
        assert_eq!(std::mem::offset_of!(Data, control_length), 24);
        assert_eq!(std::mem::offset_of!(Data, max_fps), 28);
        assert_eq!(std::mem::offset_of!(Table, update), 24);
        assert_eq!(format!("{IID_ANTI_LAG:?}").to_lowercase(), "44085fbe-e839-40c5-bf38-0ebc5ab4d0a6");
    }
}
