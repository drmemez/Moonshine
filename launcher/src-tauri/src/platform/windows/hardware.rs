use crate::hardware::Hardware;
#[cfg(test)]
#[path = "../linux/hardware.rs"]
mod linux_tests;
use windows::Win32::Graphics::Dxgi::{DXGI_ADAPTER_DESC1, IDXGIAdapter1};

/// The card the game renders on: the first hardware adapter in Windows'
/// high-performance order, the order the runtime picks from.
pub(crate) fn preferred_adapter() -> Option<(IDXGIAdapter1, DXGI_ADAPTER_DESC1)> {
    use windows::{
        Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            IDXGIFactory1, IDXGIFactory6,
        },
        core::Interface,
    };
    // SAFETY: each adapter and its descriptor come from this factory.
    unsafe {
        CreateDXGIFactory1::<IDXGIFactory1>()
            .ok()
            .and_then(|factory| {
                let preferred = factory.cast::<IDXGIFactory6>().ok();
                (0..)
                    .map_while(|index| {
                        preferred
                            .as_ref()
                            .map_or_else(
                                || factory.EnumAdapters1(index),
                                |factory| {
                                    factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                                        index,
                                        DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                                    )
                                },
                            )
                            .ok()
                    })
                    .filter_map(|adapter| adapter.GetDesc1().ok().map(|desc| (adapter, desc)))
                    .find(|(_, desc)| {
                        desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0
                            && (desc.DedicatedVideoMemory > 0
                                || matches!(desc.VendorId, 0x10de | 0x1002 | 0x8086))
                    })
            })
    }
}

pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::{Graphics::Dxgi::IDXGIDevice, System::SystemInformation::OSVERSIONINFOW},
        core::Interface,
    };

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let adapter = preferred_adapter();
    // ntdll fills the sized version structure.
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        format!(
            "{name} · {}.{}.{}",
            version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
        )
    } else {
        "Windows".into()
    };
    // Query the same adapter we name, including on hybrid systems.
    let driver = adapter.as_ref().and_then(|(device, desc)| {
        let version = unsafe { device.CheckInterfaceSupport(&IDXGIDevice::IID) }.ok()? as u64;
        (version != 0).then(|| driver_version(desc.VendorId, version))
    });
    let adapter = adapter.map(|(_, desc)| desc);
    let gpu = adapter.as_ref().map(|desc| {
        String::from_utf16_lossy(&desc.Description)
            .trim_end_matches('\0')
            .to_owned()
    });
    let display = main_display();
    Hardware {
        driver,
        arch: crate::hardware::architecture(gpu.as_deref()),
        gpu,
        vendor_id: adapter.as_ref().map(|desc| desc.VendorId),
        vram_bytes: adapter.map(|desc| desc.DedicatedVideoMemory),
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
        battery: has_battery(),
        display: display.map(|(size, _)| size),
        refresh_hz: display.and_then(|(_, hz)| hz),
    }
}

/// Width and height, then the refresh rate where Windows reports one (0
/// and 1 mean the adapter's default).
fn main_display() -> Option<([u32; 2], Option<u32>)> {
    use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW};
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // SAFETY: a null name is the main display, and the structure carries its size.
    unsafe { EnumDisplaySettingsW(windows::core::PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) }
        .as_bool()
        .then_some(([mode.dmPelsWidth, mode.dmPelsHeight], Some(mode.dmDisplayFrequency).filter(|hz| *hz > 1)))
        .filter(|([w, h], _)| *w > 0 && *h > 0)
}

fn has_battery() -> bool {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a plain query into a local structure.
    if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
        return false;
    }
    battery_flag(status.BatteryFlag)
}

/// 128 is "no system battery" and 255 "unknown status".
fn battery_flag(flag: u8) -> bool {
    !matches!(flag, 128 | 255)
}

#[cfg(test)]
#[test]
fn only_a_reported_battery_offers_the_battery_preset() {
    for (flag, battery) in [(0, true), (1, true), (2, true), (4, true), (8, true), (9, true), (128, false), (255, false)] {
        assert_eq!(battery_flag(flag), battery, "{flag}");
    }
}

#[cfg(any(windows, test))]
fn driver_version(vendor: u32, version: u64) -> String {
    if vendor == 0x10de {
        let (major, minor) = crate::pcsetup::nvidia_version(version);
        return format!("{major}.{minor:02}");
    }
    let [a, b, c, d] = [48, 32, 16, 0].map(|shift| (version >> shift) & 0xffffu64);
    format!("UMD {a}.{b}.{c}.{d}")
}

#[test]
fn only_nvidia_uses_marketing_driver_numbers() {
    let version = (32u64 << 48) | (15 << 16) | 7216;
    assert_eq!(driver_version(0x10de, version), "572.16");
    assert_eq!(driver_version(0x1002, version), "UMD 32.0.15.7216");
}
