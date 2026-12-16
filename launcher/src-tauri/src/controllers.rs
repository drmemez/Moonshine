//! The controllers Windows lists right now, named for the Controller
//! settings. Read from the Raw Input device list, so no pad is opened and
//! the game's own HID readers are never in the way.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Controller {
    pub name: String,
    /// `playstation`, `xbox` or `other`.
    pub family: &'static str,
    pub bluetooth: bool,
}

const SONY: u16 = 0x054C;
const MICROSOFT: u16 = 0x045E;

fn product_name(vendor: u16, product: u16) -> Option<(&'static str, &'static str)> {
    Some(match (vendor, product) {
        (SONY, 0x0CE6) => ("DualSense", "playstation"),
        (SONY, 0x0DF2) => ("DualSense Edge", "playstation"),
        (SONY, 0x05C4) => ("DualShock 4", "playstation"),
        (SONY, 0x09CC) => ("DualShock 4 (second version)", "playstation"),
        (SONY, 0x0BA0) => ("DualShock 4 wireless adapter", "playstation"),
        (MICROSOFT, _) => ("Xbox controller", "xbox"),
        _ => return None,
    })
}

/// A HID device path's vendor and product id, and whether it came over
/// Bluetooth: `vid_054c&pid_0ce6` on USB, `vid&0002054c_pid&0ce6` on
/// Bluetooth (the same forms the game's reader parses).
fn ids(path: &str) -> Option<(u16, u16, bool)> {
    let path = path.to_ascii_lowercase();
    let hex = |key: &str| -> Option<u16> {
        let at = path.find(key)? + key.len();
        u16::from_str_radix(path.get(at..at + 4)?, 16).ok()
    };
    if let (Some(vendor), Some(product)) = (hex("vid_"), hex("pid_")) {
        return Some((vendor, product, path.contains("{00001124-0000-1000-8000-00805f9b34fb}")));
    }
    Some((hex("vid&0002").or_else(|| hex("vid&0001"))?, hex("pid&")?, true))
}

/// One entry per pad: a pad can list a collection per transport and
/// several collections per device.
fn named(paths: impl IntoIterator<Item = String>) -> Vec<Controller> {
    let mut found: Vec<Controller> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        let Some((vendor, product, bluetooth)) = ids(&path) else { continue };
        // The instance segment tells two pads of one model apart.
        let lower = path.to_ascii_lowercase();
        let key = (vendor, product, bluetooth, lower.rsplit('#').nth(1).unwrap_or_default().to_owned());
        if !seen.insert(key) {
            continue;
        }
        let (name, family) = product_name(vendor, product)
            .map(|(name, family)| (name.to_owned(), family))
            .unwrap_or_else(|| (format!("Controller {vendor:04X}:{product:04X}"), "other"));
        found.push(Controller { name, family, bluetooth });
    }
    found
}

#[cfg(windows)]
pub fn connected() -> Vec<Controller> {
    use windows::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RID_DEVICE_INFO, RIDI_DEVICEINFO,
        RIDI_DEVICENAME, RIM_TYPEHID,
    };
    const GENERIC_DESKTOP: u16 = 0x01;
    const JOYSTICK: u16 = 0x04;
    const GAMEPAD: u16 = 0x05;
    const MULTI_AXIS: u16 = 0x08;

    let entry = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    // SAFETY: a count query with no buffer.
    if unsafe { GetRawInputDeviceList(None, &mut count, entry) } == u32::MAX || count == 0 {
        return Vec::new();
    }
    // Devices can arrive between the two calls: leave room for a few.
    let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 8];
    let mut room = list.len() as u32;
    // SAFETY: `list` holds `room` entries of the size given.
    let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut room, entry) };
    if got == u32::MAX {
        return Vec::new();
    }
    list.truncate(got as usize);
    let paths = list.into_iter().filter(|device| device.dwType == RIM_TYPEHID).filter_map(|device| {
        let mut info = RID_DEVICE_INFO { cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
        let mut size = info.cbSize;
        // SAFETY: `info` is a RID_DEVICE_INFO of `size` bytes with cbSize set.
        let read = unsafe {
            GetRawInputDeviceInfoW(Some(device.hDevice), RIDI_DEVICEINFO, Some((&mut info as *mut RID_DEVICE_INFO).cast()), &mut size)
        };
        if read == u32::MAX {
            return None;
        }
        // SAFETY: dwType is RIM_TYPEHID, so the hid member is the one written.
        let hid = unsafe { info.Anonymous.hid };
        if hid.usUsagePage != GENERIC_DESKTOP || !matches!(hid.usUsage, JOYSTICK | GAMEPAD | MULTI_AXIS) {
            return None;
        }
        let mut chars = 0u32;
        // SAFETY: a size query for the name, in characters.
        unsafe { GetRawInputDeviceInfoW(Some(device.hDevice), RIDI_DEVICENAME, None, &mut chars) };
        if chars == 0 {
            return None;
        }
        let mut name = vec![0u16; chars as usize];
        // SAFETY: `name` holds `chars` UTF-16 units.
        let read = unsafe { GetRawInputDeviceInfoW(Some(device.hDevice), RIDI_DEVICENAME, Some(name.as_mut_ptr().cast()), &mut chars) };
        (read != u32::MAX).then(|| String::from_utf16_lossy(&name[..read as usize]).trim_end_matches('\0').to_owned())
    });
    named(paths)
}

#[cfg(not(windows))]
pub fn connected() -> Vec<Controller> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_pads_are_named_on_usb_and_bluetooth() {
        let paths = [
            r"\\?\HID#VID_054C&PID_0CE6&MI_03#8&1a2b3c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
            r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&0df2#9&2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
            r"\\?\HID#VID_054C&PID_09CC&MI_03#7&aa&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
            r"\\?\HID#VID_045E&PID_0B12&IG_00#a&bb&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
            r"\\?\HID#VID_2DC8&PID_6001#c&dd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}",
        ];
        let found = named(paths.map(String::from));
        let summary: Vec<_> = found.iter().map(|c| (c.name.as_str(), c.family, c.bluetooth)).collect();
        assert_eq!(
            summary,
            [
                ("DualSense", "playstation", false),
                ("DualSense Edge", "playstation", true),
                ("DualShock 4 (second version)", "playstation", false),
                ("Xbox controller", "xbox", false),
                ("Controller 2DC8:6001", "other", false),
            ]
        );
    }

    #[test]
    fn one_pad_listed_twice_is_one_controller_and_two_pads_stay_two() {
        let one = r"\\?\HID#VID_054C&PID_0CE6&MI_03#8&1a2b3c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let other = r"\\?\HID#VID_054C&PID_0CE6&MI_03#8&9f8e7d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(named([one, one].map(String::from)).len(), 1);
        assert_eq!(named([one, other].map(String::from)).len(), 2);
        assert!(named(["keyboard".to_owned()]).is_empty());
    }
}
