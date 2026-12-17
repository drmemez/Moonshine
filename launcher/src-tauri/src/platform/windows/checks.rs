pub(crate) use super::pagefile::*;
use crate::{
    config::Config,
    pcsetup::{
        Check, Facts, Status, check_game_files, check_preset, check_shader_replace, cpu_check,
        setup_runner,
    },
    process::command,
};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
// ---------------------------------------------------------------------------
// Small Windows readers, through the tools every Windows has (reg, tasklist).
// ---------------------------------------------------------------------------

pub(crate) fn run(program: &str, args: &[&str]) -> Option<String> {
    let out = command(program).args(args).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The data of value `name` under `key` as `reg query` prints it.
pub(crate) fn reg_value(key: &str, name: &str) -> Option<String> {
    let text = run("reg.exe", &["query", key, "/v", name])?;
    parse_reg_value(&text, name)
}

pub(crate) fn parse_reg_value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let rest = line.strip_prefix(name)?;
        if !rest.starts_with(char::is_whitespace) {
            return None;
        }
        let rest = rest.trim_start();
        // An empty value has nothing after its type.
        let (kind, data) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        kind.starts_with("REG_").then(|| data.trim().to_owned())
    })
}

/// Lower-case image names of the running processes.
pub(crate) fn processes() -> Vec<String> {
    run("tasklist.exe", &["/FO", "CSV", "/NH"])
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix('"')?
                .split('"')
                .next()
                .map(str::to_ascii_lowercase)
        })
        .collect()
}

fn elevated_powershell_command(script: &str) -> String {
    let inner = super::profile::ps_single_quote(script);
    format!(
        "try {{ $p = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop -ArgumentList '-NoProfile','-NonInteractive','-Command',{inner} }} catch {{ exit 1223 }}; if (-not $p) {{ exit 1223 }}; exit $p.ExitCode"
    )
}

/// Runs `script` in an elevated PowerShell (one UAC prompt) and waits for it.
/// A declined prompt (Start-Process fails, no process) exits 1223
/// (ERROR_CANCELLED), not `exit $null`, which is 0.
pub(crate) fn elevated_powershell(script: &str) -> Result<()> {
    let outer = elevated_powershell_command(script);
    let status = command("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &outer,
        ])
        .status()
        .context("Starting PowerShell")?;
    if !status.success() {
        bail!("The change was not made (administrator approval canceled or failed).");
    }
    Ok(())
}
/// The real graphics cards, in the high-performance order the game picks from.
#[cfg(windows)]
pub(crate) fn hardware_adapters() -> Vec<(
    windows::Win32::Graphics::Dxgi::IDXGIAdapter1,
    windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_DESC1,
)> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
    };
    use windows::core::Interface;
    // SAFETY: plain DXGI queries; the descriptors are filled by DXGI.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return Vec::new();
        };
        let mut adapters: Vec<IDXGIAdapter1> = Vec::new();
        if let Ok(f6) = factory.cast::<IDXGIFactory6>() {
            let mut i = 0;
            while let Ok(a) = f6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                i,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            ) {
                adapters.push(a);
                i += 1;
            }
        } else {
            let mut i = 0;
            while let Ok(a) = factory.EnumAdapters1(i) {
                adapters.push(a);
                i += 1;
            }
        }
        adapters
            .into_iter()
            .filter_map(|a| a.GetDesc1().ok().map(|d| (a, d)))
            .filter(|(_, d)| d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
            // Real GPUs only: virtual display adapters (Parsec, remote
            // desktop) have no video memory and are no choice for a game.
            .filter(|(_, d)| {
                d.DedicatedVideoMemory > 0 || matches!(d.VendorId, 0x10de | 0x1002 | 0x8086)
            })
            .collect()
    }
}

#[cfg(windows)]
pub(crate) fn facts() -> Facts {
    use windows::Win32::{
        Graphics::Dxgi::IDXGIDevice,
        System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    };
    use windows::core::Interface;
    let mut facts = Facts::default();
    let hardware = hardware_adapters();
    facts.adapters = hardware.len();
    if let Some((adapter, desc)) = hardware.first() {
        facts.gpu = String::from_utf16_lossy(&desc.Description)
            .trim_end_matches('\0')
            .to_owned();
        facts.vendor = desc.VendorId;
        facts.vram_gb = desc.DedicatedVideoMemory as f64 / (1u64 << 30) as f64;
        // SAFETY: a live adapter from the list above.
        if desc.VendorId == 0x10de
            && let Ok(umd) = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }
        {
            facts.nvidia_driver = Some(nvidia_version(umd as u64));
        }
        if desc.VendorId == 0x1002 {
            facts.amd_driver = amd_driver(&facts.gpu);
        }
    }
    let mut memory = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: a sized struct the call fills.
    if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
        facts.ram_gb = memory.ullTotalPhys as f64 / (1u64 << 30) as f64;
    }
    facts
}

/// NVIDIA's version from the user-mode driver version `a.b.c.d` (e.g.
/// 32.0.15.7216 → 572.16): the last digit of `c` and the four of `d`.
pub(crate) fn nvidia_version(umd: u64) -> (u32, u32) {
    let c = ((umd >> 16) & 0xffff) as u32;
    let d = (umd & 0xffff) as u32;
    let joined = (c % 10) * 10000 + d;
    (joined / 100, joined % 100)
}

/// The oldest NVIDIA driver the Setup tab is happy with.
const MIN_NVIDIA_DRIVER: (u32, u32) = (572, 16);

/// Adrenalin 24.7.1, the first with Anti-Lag 2 for Direct3D 12.
const AMD_ANTILAG2_DRIVER: (u16, u16, u16) = (24, 7, 1);
/// Where the driver gives no Adrenalin version, its date: a build is dated
/// some weeks before its release (24.7.1 came out in July 2024), so only
/// one dated before June is surely older.
const AMD_ANTILAG2_DATE: (u16, u8, u8) = (2024, 6, 1);

#[cfg(windows)]
const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// The AMD driver of the display adapter whose description is `gpu`: its
/// version and date.
#[cfg(windows)]
fn amd_driver(gpu: &str) -> Option<crate::pcsetup::AmdDriver> {
    (0..32).find_map(|index| {
        let key = format!(r"{DISPLAY_CLASS}\{index:04}");
        let desc = reg_string(&key, "DriverDesc")?;
        if !desc.eq_ignore_ascii_case(gpu.trim()) {
            return None;
        }
        let version = reg_string(&key, "RadeonSoftwareVersion").or_else(|| reg_string(&key, "DriverVersion"))?;
        let date = reg_string(&key, "DriverDate").and_then(|date| driver_date(&date));
        Some(crate::pcsetup::AmdDriver { version, date })
    })
}

#[cfg(windows)]
fn reg_string(key: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::HSTRING;

    let mut buffer = [0u16; 256];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: a string value read into a buffer of `size` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer[..(size as usize / 2).min(buffer.len())]);
    let text = text.trim_end_matches('\0').trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// A driver's date as Windows keeps it, `month-day-year`.
pub(crate) fn driver_date(text: &str) -> Option<(u16, u8, u8)> {
    let mut parts = text.trim().split('-').map(str::parse::<u16>);
    let (month, day, year) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    (parts.next().is_none() && (1..=12).contains(&month) && (1..=31).contains(&day) && year >= 2000)
        .then_some((year, month as u8, day as u8))
}

/// Adrenalin's version as AMD numbers it, year.month.revision (24.7.1).
fn adrenalin(version: &str) -> Option<(u16, u16, u16)> {
    let mut parts = version.split('.').map(str::parse::<u16>);
    let year = parts.next()?.ok()?;
    let month = parts.next()?.ok()?;
    let revision = parts.next().unwrap_or(Ok(0)).ok()?;
    (parts.next().is_none() && year < 100 && (1..=12).contains(&month)).then_some((year, month, revision))
}

pub(crate) fn amd_driver_check(version: &str, date: Option<(u16, u8, u8)>) -> Check {
    let title = "AMD driver";
    let mut detail = format!("Version {version}.");
    if let Some((year, month, day)) = date {
        detail.push_str(&format!(" Dated {year}-{month:02}-{day:02}."));
    }
    let older = match adrenalin(version) {
        Some(adrenalin) => adrenalin < AMD_ANTILAG2_DRIVER,
        None => date.is_some_and(|date| date < AMD_ANTILAG2_DATE),
    };
    if older {
        Check::new(
            "driver",
            title,
            Status::Warn,
            format!("{detail} Older than Adrenalin 24.7.1 (July 2024): update it for Anti-Lag 2."),
        )
        .fix("Get the latest driver", false, false)
    } else {
        Check::new("driver", title, Status::Ok, detail)
    }
}

// ---------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------

#[cfg(windows)]
const GPU_PREFS_SUBKEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

pub(crate) fn check_gpu(facts: &Facts) -> Check {
    let title = "Graphics card";
    if facts.gpu.is_empty() {
        return Check::new("gpu", title, Status::Info, "Could not be read.");
    }
    let vram = format!("{} · {:.0} GB VRAM", facts.gpu, facts.vram_gb);
    match facts.vendor {
        0x10de => Check::new("gpu", title, Status::Ok, vram),
        0x1002 => Check::new(
            "gpu",
            title,
            Status::Info,
            format!("{vram} · AMD Radeon (Experimental)"),
        ),
        _ => Check::new("gpu", title, Status::Warn, vram),
    }
}

/// The card's row with the first thing the probe found the game would miss.
pub(crate) fn with_caps(mut check: Check, caps: Option<super::gpuprobe::Caps>) -> Check {
    let rank = |status| match status {
        Status::Ok => 0,
        Status::Info => 1,
        Status::Warn => 2,
        Status::Bad => 3,
    };
    if let Some((status, note)) = caps.and_then(super::gpuprobe::note) {
        check.detail = format!("{} · {note}", check.detail);
        if rank(status) > rank(check.status) {
            check.status = status;
        }
    }
    check
}

pub(crate) fn check_driver(facts: &Facts) -> Option<Check> {
    if let Some(amd) = &facts.amd_driver {
        return Some(amd_driver_check(&amd.version, amd.date));
    }
    let (major, minor) = facts.nvidia_driver?;
    let title = "NVIDIA driver";
    let detail = format!("Version {major}.{minor:02}.");
    Some(if (major, minor) >= MIN_NVIDIA_DRIVER {
        Check::new("driver", title, Status::Ok, detail)
    } else {
        Check::new(
            "driver",
            title,
            Status::Warn,
            format!("{detail} Older than {}.{:02}: update for DLSS 4 / Frame Generation and fewer driver resets.", MIN_NVIDIA_DRIVER.0, MIN_NVIDIA_DRIVER.1),
        )
        .fix("Get the latest driver", false, false)
    })
}

pub(crate) fn check_nvprofile(facts: &Facts, exe: &Path, root: &Path) -> Option<Check> {
    if facts.vendor != 0x10de {
        return None;
    }
    crate::instance::probe(exe.parent()?, || {
        let code = command(exe)
            .current_dir(root)
            .arg("nvprofile")
            .status()
            .ok()?
            .code();
        Some(nvprofile_check(code))
    })
}

pub(crate) fn nvprofile_check(code: Option<i32>) -> Check {
    let title = "NVIDIA shader cache profile";
    match code {
        Some(0) => Check::new("nvprofile", title, Status::Ok, "The driver's shader heap is raised for moonshine-runtime.exe (fewer 0x887A0005 device resets)."),
        Some(2) => Check::new("nvprofile", title, Status::Warn, "The driver's shader heap is at its default 512 MB: 8 GB cards can hit 0x887A0005 device resets.")
            .fix("Apply NVIDIA profile", true, false),
        _ => Check::new("nvprofile", title, Status::Info, "Could not be checked."),
    }
}

// Registry value names are full executable paths. Let Windows match them
// case-insensitively without a round trip through the console code page.
#[cfg(windows)]
pub(crate) fn gpu_pref_value(exe: &Path) -> Result<String> {
    use windows::Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
    };
    use windows::core::HSTRING;

    let key = HSTRING::from(GPU_PREFS_SUBKEY);
    let name = HSTRING::from(exe.as_os_str());
    let mut size = 0u32;
    // SAFETY: both names are NUL-terminated. No data buffer on the size query.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(String::new());
    }
    status.ok()?;
    // Allow room for Windows to terminate a stored string missing its final NUL.
    let mut data = vec![0u16; (size as usize).div_ceil(2) + 1];
    size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: size is the writable byte capacity of the UTF-16 buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()?;
    }
    data.truncate(size as usize / 2);
    Ok(String::from_utf16(&data)?.trim_end_matches('\0').to_owned())
}

pub(crate) fn gpu_preference(field: &str) -> Option<&str> {
    let (key, value) = field.split_once('=')?;
    key.trim()
        .eq_ignore_ascii_case("GpuPreference")
        .then(|| value.trim())
}

// The same REG_SZ can contain other graphics settings for this executable.
#[cfg(any(windows, test))]
pub(crate) fn high_performance_value(current: &str) -> String {
    let mut value = String::from("GpuPreference=2;");
    for field in current.split(';') {
        if !field.trim().is_empty() && gpu_preference(field).is_none() {
            value.push_str(field);
            value.push(';');
        }
    }
    value
}

#[cfg(windows)]
pub(crate) fn set_gpu_pref_high(exe: &Path) -> Result<()> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::core::HSTRING;

    let value = high_performance_value(&gpu_pref_value(exe)?);
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let size = u32::try_from(std::mem::size_of_val(data.as_slice()))?;
    // SAFETY: names and REG_SZ are NUL-terminated, and size includes the terminator.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(GPU_PREFS_SUBKEY),
            &HSTRING::from(exe.as_os_str()),
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size,
        )
        .ok()?;
    }
    Ok(())
}

pub(crate) fn check_gpu_preference(facts: &Facts, exe: &Path) -> Option<Check> {
    if facts.adapters < 2 {
        return None;
    }
    Some(gpu_pref_check(gpu_pref_value(exe).as_deref().ok()))
}

pub(crate) fn gpu_pref_check(value: Option<&str>) -> Check {
    let title = "GPU used by moonshine-runtime.exe";
    let Some(value) = value else {
        return Check::new("gpupref", title, Status::Info, "Could not be checked.");
    };
    if value.split(';').find_map(gpu_preference) == Some("2") {
        Check::new("gpupref", title, Status::Ok, "Set to High performance.")
    } else {
        Check::new(
            "gpupref",
            title,
            Status::Warn,
            "This PC has more than one GPU. Windows may run the game on the integrated one (very slow, or 0xC0000409 crashes).",
        )
        .fix("Use High performance GPU", false, false)
    }
}

#[cfg(windows)]
pub(crate) fn hw_sch_mode() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;

    let mut data = 0u32;
    let mut size = std::mem::size_of_val(&data) as u32;
    // SAFETY: the requested type and the buffer are both one DWORD.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers"),
            w!("HwSchMode"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    (status.is_ok() && size == 4).then_some(data)
}

pub(crate) fn check_hags(facts: &Facts) -> Option<Check> {
    (facts.vendor == 0x10de).then(|| hags_check(hw_sch_mode()))
}

pub(crate) fn hags_check(mode: Option<u32>) -> Check {
    let title = "Hardware-accelerated GPU scheduling";
    match mode {
        Some(2) => Check::new(
            "hags",
            title,
            Status::Ok,
            "On (needed for DLSS Frame Generation).",
        ),
        Some(1) => Check::new(
            "hags",
            title,
            Status::Warn,
            "Off: DLSS Frame Generation cannot run without it.",
        )
        .fix("Turn on", true, true),
        // A missing override, an unknown mode or a failed read cannot establish Off (#269).
        _ => Check::new("hags", title, Status::Info, "Could not be checked."),
    }
}

const POWER_SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const ULTIMATE_PERFORMANCE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

/// The active plan's GUID. `powercfg` words its line in the system's
/// language; the GUID is the same in every one.
pub(crate) fn parse_power_plan(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .find(|word| word.len() == 36 && word.matches('-').count() == 4)
        .map(str::to_ascii_lowercase)
}

/// Two-die X3D parts: AMD's chipset driver parks the die without the extra
/// cache for games only under the Balanced plan.
pub(crate) fn two_die_x3d(cpu: &str) -> bool {
    let cpu = cpu.to_ascii_uppercase();
    ["7900X3D", "7950X3D", "9900X3D", "9950X3D"]
        .iter()
        .any(|model| cpu.contains(model))
}

pub(crate) fn power_plan_check(plan: Option<&str>, cpu: &str) -> Check {
    let title = "Power plan";
    let fast = matches!(plan, Some(HIGH_PERFORMANCE | ULTIMATE_PERFORMANCE));
    match plan {
        None => Check::new("powerplan", title, Status::Info, "Could not be checked."),
        Some(POWER_SAVER) => Check::new(
            "powerplan",
            title,
            Status::Warn,
            "Power saver: Windows lowers performance to save energy, which can cost frame rate. Switch to Balanced here or in Control Panel > Power Options.",
        )
        .fix("Switch to Balanced", false, false),
        Some(BALANCED) => Check::new("powerplan", title, Status::Ok, "Balanced."),
        _ if fast && two_die_x3d(cpu) => Check::new(
            "powerplan",
            title,
            Status::Warn,
            "High performance: on this X3D CPU, AMD's driver moves games onto the cores with the extra cache only under Balanced. Switch to Balanced here or in Control Panel > Power Options.",
        )
        .fix("Switch to Balanced", false, false),
        _ if fast => Check::new(
            "powerplan",
            title,
            Status::Info,
            "High performance: the CPU keeps its clocks up even with little to do, so it runs warmer for little gain over Balanced.",
        ),
        Some(_) => Check::new("powerplan", title, Status::Info, "A custom plan."),
    }
}

fn check_power_plan() -> Check {
    let plan = run("powercfg.exe", &["/getactivescheme"]).and_then(|text| parse_power_plan(&text));
    let cpu = reg_value(
        r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .unwrap_or_default();
    power_plan_check(plan.as_deref(), &cpu)
}

/// `GetSystemPowerStatus`'s line status (0 battery, 1 mains, 255 unknown)
/// and battery flag (128 none, 255 unknown); `None` without a battery.
pub(crate) fn power_source_check(line: u8, battery: u8) -> Option<Check> {
    let title = "Power source";
    match (line, battery) {
        (_, 128 | 255) => None,
        (1, _) => Some(Check::new("power", title, Status::Ok, "Plugged in.")),
        (0, _) => Some(Check::new(
            "power",
            title,
            Status::Warn,
            "On battery: laptops lower CPU and GPU power to save charge, so frame rates drop. Plug in, or pick Battery under Tuned for this PC.",
        )),
        _ => Some(Check::new(
            "power",
            title,
            Status::Info,
            "Could not be checked.",
        )),
    }
}

fn check_power_source() -> Option<Check> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a plain query into a local structure.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    power_source_check(status.ACLineStatus, status.BatteryFlag)
}

/// Rates are whole hertz as Windows lists them (59 for 59.94), so one
/// below the highest still counts as set to it.
pub(crate) fn refresh_check(current: u32, highest: u32) -> Check {
    let title = "Display refresh rate";
    if current <= 1 || highest <= 1 {
        Check::new("refresh", title, Status::Info, "Could not be checked.")
    } else if current + 1 < highest {
        Check::new(
            "refresh",
            title,
            Status::Warn,
            format!(
                "Windows runs your main display at {current} Hz, but it supports {highest} Hz at this resolution. Set it to {highest} Hz in Settings > System > Display > Advanced display to see frame rates above {current}."
            ),
        )
        .fix("Open display settings", false, false)
    } else {
        Check::new("refresh", title, Status::Ok, format!("{current} Hz."))
    }
}

fn check_refresh() -> Check {
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplaySettingsW,
    };
    use windows::core::PCWSTR;

    let mode = |index: ENUM_DISPLAY_SETTINGS_MODE| {
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: a null name is the main display, and the structure carries its size.
        unsafe { EnumDisplaySettingsW(PCWSTR::null(), index, &mut mode) }
            .as_bool()
            .then_some(mode)
    };
    let Some(now) = mode(ENUM_CURRENT_SETTINGS) else {
        return refresh_check(0, 0);
    };
    let highest = (0..)
        .map_while(|index| mode(ENUM_DISPLAY_SETTINGS_MODE(index)))
        .filter(|m| (m.dmPelsWidth, m.dmPelsHeight) == (now.dmPelsWidth, now.dmPelsHeight))
        .map(|m| m.dmDisplayFrequency)
        .fold(now.dmDisplayFrequency, u32::max);
    refresh_check(now.dmDisplayFrequency, highest)
}

const BUS_SATA: i32 = 11;
const BUS_NVME: i32 = 17;

/// `spinning` is the drive's seek penalty, `bus` its `STORAGE_BUS_TYPE`.
pub(crate) fn game_drive_check(spinning: Option<bool>, bus: Option<i32>) -> Check {
    let title = "Game drive";
    match (spinning, bus) {
        (Some(true), _) => Check::new(
            "drive",
            title,
            Status::Warn,
            "Hard drive: the game was made for a console SSD and streams the city from disk while you play, so expect hitches and long loading. Move the game folder to an SSD.",
        ),
        (_, Some(BUS_NVME)) => Check::new("drive", title, Status::Ok, "NVMe SSD."),
        (Some(false), Some(BUS_SATA)) => Check::new("drive", title, Status::Ok, "SATA SSD."),
        (Some(false), _) => Check::new("drive", title, Status::Ok, "SSD."),
        (None, _) => Check::new("drive", title, Status::Info, "Could not be checked."),
    }
}

/// One storage property of `volume`, when the reply reaches `needed`
/// bytes (the end of the field read); a reply can be cut short.
fn storage_property<T: Default>(
    volume: windows::Win32::Foundation::HANDLE,
    property: windows::Win32::System::Ioctl::STORAGE_PROPERTY_ID,
    needed: usize,
) -> Option<T> {
    use windows::Win32::System::IO::DeviceIoControl;
    use windows::Win32::System::Ioctl::{
        IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
    };

    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: property,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut out = T::default();
    let mut returned = 0;
    // SAFETY: both buffers live across the call and their sizes are given.
    let ok = unsafe {
        DeviceIoControl(
            volume,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            std::mem::size_of_val(&query) as u32,
            Some((&raw mut out).cast()),
            std::mem::size_of::<T>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .is_ok();
    (ok && returned as usize >= needed).then_some(out)
}

/// The device of the volume that holds `path`, such as `\\?\Volume{...}`. For a
/// drive mounted in a folder that is the mounted drive, not the one the folder
/// is on.
fn volume_device(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut root = vec![0u16; wide.len().max(261)];
    let mut name = [0u16; 64];
    // SAFETY: both strings are NUL-terminated, and each buffer goes with its length.
    unsafe {
        GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut root).ok()?;
        GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name).ok()?;
    }
    let len = name.iter().position(|&c| c == 0)?;
    let name = String::from_utf16(&name[..len]).ok()?;
    Some(name.trim_end_matches('\\').to_owned())
}

fn check_game_drive(game_dir: &Path) -> Check {
    // Resolving first follows a junction to the drive that really holds the files.
    match std::fs::canonicalize(game_dir)
        .ok()
        .and_then(|path| volume_device(&path))
    {
        Some(device) => {
            let (spinning, bus) = probe(&device);
            game_drive_check(spinning, bus)
        }
        None => game_drive_check(None, None),
    }
}

/// Whether the volume behind `device` spins, and its bus, as far as it says.
fn probe(device: &str) -> (Option<bool>, Option<i32>) {
    use std::mem::offset_of;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
    use windows::Win32::System::Ioctl::{
        DEVICE_SEEK_PENALTY_DESCRIPTOR, STORAGE_DEVICE_DESCRIPTOR, StorageDeviceProperty,
        StorageDeviceSeekPenaltyProperty,
    };

    // No access rights are needed to ask a volume what it is.
    let Ok(file) = std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
        .open(device)
    else {
        return (None, None);
    };
    let volume = HANDLE(file.as_raw_handle());
    let spinning = storage_property::<DEVICE_SEEK_PENALTY_DESCRIPTOR>(
        volume,
        StorageDeviceSeekPenaltyProperty,
        offset_of!(DEVICE_SEEK_PENALTY_DESCRIPTOR, IncursSeekPenalty) + 1,
    )
    .map(|seek| seek.IncursSeekPenalty);
    // The descriptor's fixed part holds the bus; its strings follow and are not needed.
    let bus = storage_property::<STORAGE_DEVICE_DESCRIPTOR>(
        volume,
        StorageDeviceProperty,
        offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType) + 4,
    )
    .map(|device| device.BusType.0);
    (spinning, bus)
}

/// Programs that remap controllers (and can swap or double buttons) and
/// overlays that hook the game's presentation.
const REMAPPERS: &[(&str, &str)] = &[
    ("ds4windows.exe", "DS4Windows"),
    ("dsx.exe", "DSX"),
    ("rewasd.exe", "reWASD"),
    ("rewasdengine.exe", "reWASD"),
    ("x360ce.exe", "x360ce"),
    ("joytokey.exe", "JoyToKey"),
    ("antimicrox.exe", "AntiMicroX"),
];
const OVERLAYS: &[(&str, &str)] = &[
    ("rtss.exe", "RivaTuner Statistics Server"),
    ("msiafterburner.exe", "MSI Afterburner"),
];

pub(crate) fn running(list: &[(&str, &'static str)], procs: &[String]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = list
        .iter()
        .filter(|(exe, _)| procs.iter().any(|p| p == exe))
        .map(|(_, n)| *n)
        .collect();
    found.dedup();
    found
}

pub(crate) fn check_controllers(procs: &[String]) -> Check {
    let title = "Controller remappers";
    let found = running(REMAPPERS, procs);
    if found.is_empty() {
        Check::new(
            "remappers",
            title,
            Status::Ok,
            "None running. If buttons still feel swapped, turn off Steam Input for Moonshine (when added to Steam) and the controller's own remap app (e.g. SCUF).",
        )
    } else {
        Check::new(
            "remappers",
            title,
            Status::Warn,
            format!(
                "{} running: it can swap triggers and bumpers or send each button twice. Close it while playing (Moonshine reads Xbox, PlayStation and most pads directly).",
                found.join(", ")
            ),
        )
    }
}

pub(crate) fn check_overlays(procs: &[String]) -> Option<Check> {
    let found = running(OVERLAYS, procs);
    (!found.is_empty()).then(|| {
        Check::new(
            "overlays",
            "Overlays",
            Status::Warn,
            format!("{} running: its overlay can crash Frame Generation or cost frames. Close it if you have problems.", found.join(", ")),
        )
    })
}

#[cfg(windows)]
pub(crate) fn free_gb(path: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::PCWSTR};

    let dir = path.ancestors().find(|p| p.is_dir())?;
    let mut wide: Vec<u16> = dir.as_os_str().encode_wide().collect();
    // GetDiskFreeSpaceExW requires a trailing separator for UNC shares.
    if !wide.ends_with(&[b'\\' as u16]) && !wide.ends_with(&[b'/' as u16]) {
        wide.push(b'\\' as u16);
    }
    wide.push(0);
    let mut free_bytes = 0u64;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `free_bytes` is a valid out pointer.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_bytes), None, None) }.ok()?;
    Some(free_bytes as f64 / (1u64 << 30) as f64)
}

pub(crate) fn check_memory(facts: &Facts, cache_dir: &Path) -> Check {
    let title = "Memory and disk";
    let mut notes = Vec::new();
    let mut status = Status::Ok;
    if facts.ram_gb > 0.0 {
        if facts.ram_gb < 15.0 {
            status = Status::Warn;
            notes.push(format!("{:.0} GB RAM: 16 GB or more is needed; keep the pagefile System Managed and close other apps.", facts.ram_gb));
        } else {
            notes.push(format!("{:.0} GB RAM.", facts.ram_gb));
        }
    }
    if let Some(free) = (!cache_dir.as_os_str().is_empty())
        .then(|| free_gb(cache_dir))
        .flatten()
    {
        if free < 20.0 {
            status = Status::Warn;
            notes.push(format!(
                "Only {free:.0} GB free on the shader cache drive: keep at least 20 GB free."
            ));
        } else {
            notes.push(format!("{free:.0} GB free on the shader cache drive."));
        }
    }
    Check::new("memory", title, status, notes.join(" "))
}

/// Every check, for the launcher's config and the settings it read.
pub(crate) fn run_checks(config: &Config, root: &Path, console: &str, texture: &str) -> Vec<Check> {
    let facts = facts();
    let procs = processes();
    let mut checks = vec![with_caps(check_gpu(&facts), super::gpuprobe::caps())];
    checks.extend(check_driver(&facts));
    checks.extend(check_preset(&facts, console, texture));
    checks.push(check_pagefile(&facts));
    if let Ok(exe) = setup_runner(&config.paths.larp_exe) {
        if let Some(reason) = crate::cpu::incompatibility(exe) {
            checks.push(cpu_check(reason));
        } else {
            checks.extend(check_nvprofile(&facts, exe, root));
        }
        checks.extend(check_gpu_preference(&facts, exe));
    }
    checks.extend(check_hags(&facts));
    checks.push(check_refresh());
    checks.push(check_power_plan());
    checks.extend(check_power_source());
    checks.push(check_game_files(&config.paths.game_dir));
    checks.push(check_game_drive(&config.paths.game_dir));
    checks.push(check_shader_replace(config, root));
    checks.push(check_controllers(&procs));
    checks.extend(check_overlays(&procs));
    checks.push(check_memory(&facts, &config.paths.cache_dir));
    checks
}

pub(crate) enum SetupFix<'a> {
    Pagefile,
    Hags,
    NvProfile(&'a Path),
    GpuPref(&'a Path),
    Shaders,
    Balanced,
    Display,
}

// An explicit fix can arrive independently of the last automatic check.
pub(crate) fn setup_fix<'a>(id: &str, exe: &'a Path) -> Result<SetupFix<'a>> {
    match id {
        "pagefile" => Ok(SetupFix::Pagefile),
        "hags" => Ok(SetupFix::Hags),
        "nvprofile" => Ok(SetupFix::NvProfile(setup_runner(exe)?)),
        "gpupref" => Ok(SetupFix::GpuPref(setup_runner(exe)?)),
        "shaders" => Ok(SetupFix::Shaders),
        "powerplan" => Ok(SetupFix::Balanced),
        "refresh" => Ok(SetupFix::Display),
        other => bail!("Nothing to apply for {other}"),
    }
}

const PAGEFILE_BEFORE: &str = "pagefile-before.txt";

/// The previous setting is written to `before` first, unless an earlier fix
/// already left one there, and nothing changes if that write fails: the
/// fix drops custom pagefiles on other drives, so it must be undoable.
fn pagefile_fix_script(sys_drive: &str, before: &Path) -> String {
    let drive = extract_drive(sys_drive).unwrap_or_else(|| "C:".into());
    let before = super::profile::ps_single_quote(&before.to_string_lossy());
    format!(
        "$k = 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management'; \
         $old = (Get-ItemProperty -Path $k -Name PagingFiles -ErrorAction SilentlyContinue).PagingFiles; \
         if ($old -and -not (Test-Path -LiteralPath {before})) {{ Set-Content -LiteralPath {before} -Value $old -Encoding UTF8 -ErrorAction Stop }}; \
         Set-ItemProperty -Path $k -Name PagingFiles -Type MultiString -Value '{drive}\\pagefile.sys 0 0' -ErrorAction Stop"
    )
}

/// Applies the system fix of check `id` (the preset is the frontend's).
pub(crate) fn apply(id: &str, config: &Config, root: &Path) -> Result<String> {
    let _installation = crate::instance::lock_setup(id, root, config)?;
    match setup_fix(id, &config.paths.larp_exe)? {
        SetupFix::Pagefile => {
            let sys_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
            elevated_powershell(&pagefile_fix_script(&sys_drive, &root.join(PAGEFILE_BEFORE)))?;
            Ok("Pagefile set to System Managed. Restart Windows to apply it. The previous setting is in pagefile-before.txt in Moonshine's folder.".into())
        }
        SetupFix::Hags => {
            elevated_powershell(
                "Set-ItemProperty -Path 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' -Name HwSchMode -Type DWord -Value 2",
            )?;
            Ok(
                "Hardware-accelerated GPU scheduling turned on. Restart Windows to apply it."
                    .into(),
            )
        }
        SetupFix::NvProfile(exe) => {
            if let Some(reason) = crate::cpu::incompatibility(exe) {
                bail!(reason);
            }
            if crate::process::run_nvprofile_elevated(exe, root) {
                Ok("NVIDIA shader cache profile applied.".into())
            } else {
                bail!(
                    "The NVIDIA profile was not applied (administrator approval canceled or failed)."
                )
            }
        }
        SetupFix::GpuPref(exe) => {
            set_gpu_pref_high(exe).context("Windows refused the GPU preference.")?;
            Ok("moonshine-runtime.exe now runs on the High performance GPU.".into())
        }
        SetupFix::Shaders => crate::pcsetup::shaders::clean_shaders(config, root),
        SetupFix::Balanced => {
            let ok = command("powercfg.exe").args(["/setactive", BALANCED]).status().is_ok_and(|s| s.success());
            ensure!(ok, "Windows did not switch the power plan. Choose Balanced in Control Panel > Power Options.");
            Ok("Power plan set to Balanced. Switch back any time in Control Panel > Power Options.".into())
        }
        SetupFix::Display => {
            let ok = command("explorer.exe").arg("ms-settings:display-advanced").spawn().is_ok();
            ensure!(ok, "Could not open Windows display settings.");
            Ok("Windows display settings opened. Pick the highest refresh rate under Choose a refresh rate.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_gb_handles_verbatim_paths_missing_leaf_dirs_and_rejects_shell_metachars() {
        let dir = tempfile::tempdir().unwrap();
        let nested_missing = dir.path().join("uncreated").join("cache");
        assert!(free_gb(&nested_missing).is_some_and(|gb| gb >= 0.0));

        let verbatim = dir.path().canonicalize().unwrap();
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"));
        assert!(free_gb(&verbatim).is_some_and(|gb| gb >= 0.0));

        // Crafted relative path containing quotes/PowerShell syntax must never execute anything.
        assert_eq!(free_gb(Path::new("C'); Start-Process calc; #")), None);
        assert_eq!(free_gb(Path::new("")), None);
    }

    fn plain_letter(path: &Path) -> char {
        use std::path::{Component, Prefix};
        match std::fs::canonicalize(path).unwrap().components().next() {
            Some(Component::Prefix(p)) => match p.kind() {
                Prefix::Disk(l) | Prefix::VerbatimDisk(l) => l as char,
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_volume_device_is_found_with_or_without_the_verbatim_prefix() {
        let dir = std::env::temp_dir();
        let plain = volume_device(&dir).expect("temp dir volume");
        assert!(
            plain.starts_with(r"\\?\Volume{") && plain.ends_with('}'),
            "{plain}"
        );
        let verbatim = volume_device(&std::fs::canonicalize(&dir).unwrap()).expect("verbatim");
        assert_eq!(plain, verbatim);
        assert!(volume_device(Path::new("")).is_none());
        // A lettered drive answers the same through its volume as through its letter.
        let letter = plain_letter(&dir);
        assert_eq!(probe(&plain), probe(&format!(r"\\.\{letter}:")));
    }

    #[test]
    fn pagefile_fix_script_sanitizes_system_drive_and_elevated_quotes_unicode() {
        let before = Path::new(r"C:\Games\Bob's Games\pagefile-before.txt");
        let clean = pagefile_fix_script(r"d:\", before);
        assert!(clean.contains(r"-Value 'D:\pagefile.sys 0 0'"), "{clean}");
        // The old value is kept before anything changes, and never over an earlier copy.
        let kept = clean.find("Set-Content -LiteralPath 'C:\\Games\\Bob''s Games\\pagefile-before.txt'").expect(&clean);
        assert!(kept < clean.find("Set-ItemProperty").unwrap(), "{clean}");
        assert!(clean.contains("-not (Test-Path -LiteralPath 'C:\\Games\\Bob''s Games\\pagefile-before.txt')"), "{clean}");

        let tainted = pagefile_fix_script("'; calc.exe; #", before);
        assert!(tainted.contains(r"-Value 'C:\pagefile.sys 0 0'"), "{tainted}");
        assert!(!tainted.contains("calc.exe"), "{tainted}");

        let outer = elevated_powershell_command("Write-Host 'a' \u{2019}b");
        assert!(outer.contains("''a''"), "{outer}");
        assert!(outer.contains("\u{2019}\u{2019}b"), "{outer}");
    }

    #[test]
    fn amd_driver_dates_read_and_older_than_anti_lag_2_warn() {
        assert_eq!(driver_date("4-17-2026"), Some((2026, 4, 17)));
        assert_eq!(driver_date("12-1-2023"), Some((2023, 12, 1)));
        for bad in ["", "2026-04-17", "13-1-2024", "4-17", "4-17-2026-1", "a-b-c"] {
            assert_eq!(driver_date(bad), None, "{bad}");
        }
        let fresh = amd_driver_check("24.12.1", Some((2024, 12, 10)));
        assert_eq!((fresh.status, fresh.detail.as_str()), (Status::Ok, "Version 24.12.1. Dated 2024-12-10."));
        let old = amd_driver_check("24.3.1", Some((2024, 3, 20)));
        assert_eq!(old.status, Status::Warn);
        assert_eq!(
            old.detail,
            "Version 24.3.1. Dated 2024-03-20. Older than Adrenalin 24.7.1 (July 2024): update it for Anti-Lag 2."
        );
        assert_eq!(old.fix.as_deref(), Some("Get the latest driver"));
        // Adrenalin's own number wins over a build date from before its release.
        let release = amd_driver_check("24.7.1", Some((2024, 6, 24)));
        assert_eq!(release.status, Status::Ok);
        assert_eq!(amd_driver_check("24.6.1", Some((2024, 6, 3))).status, Status::Warn);
        // Without one, only a date well before it warns.
        assert_eq!(amd_driver_check("32.0.11021.1011", Some((2024, 6, 20))).status, Status::Ok);
        assert_eq!(amd_driver_check("31.0.24033.1003", Some((2024, 4, 2))).status, Status::Warn);
        assert_eq!(adrenalin("2026.04.17"), None);
        assert_eq!(adrenalin("24.12.1"), Some((24, 12, 1)));
        let undated = amd_driver_check("32.0.21042.62", None);
        assert_eq!((undated.status, undated.detail.as_str()), (Status::Ok, "Version 32.0.21042.62."));
    }

    // Reads this PC's own registry: only meaningful where an AMD driver is installed.
    #[test]
    #[ignore]
    fn amd_driver_reads_this_pcs_key() {
        let found = amd_driver("AMD Radeon(TM) Graphics");
        eprintln!("{found:?}");
        assert!(found.is_some_and(|amd| !amd.version.is_empty() && amd.date.is_some()));
    }
}
