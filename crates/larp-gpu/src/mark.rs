//! The app's M mark on the game's own window: its taskbar button, its
//! title bar and Alt+Tab. Without it the window shows Windows' blank
//! application icon, since moonshine-runtime.exe carries no icon of its own.

use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, GetSystemMetrics, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR, SM_CXICON,
    SM_CXSMICON, SendMessageW, WM_SETICON,
};

const MARK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../launcher/src-tauri/icons/icon.ico"
));

/// The image in the .ico file `ico` drawn at `size` pixels or the nearest
/// size above it, else its largest.
fn image(ico: &[u8], size: i32) -> Option<&[u8]> {
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    let mut best: Option<(i32, &[u8])> = None;
    for i in 0..count {
        let entry = ico.get(6 + 16 * i..22 + 16 * i)?;
        let side = if entry[0] == 0 { 256 } else { i32::from(entry[0]) };
        let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let at = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let bytes = ico.get(at..at.checked_add(len)?)?;
        let better = match best {
            None => true,
            Some((have, _)) if have < size => side > have,
            Some((have, _)) => side >= size && side < have,
        };
        if better {
            best = Some((side, bytes));
        }
    }
    best.map(|(_, bytes)| bytes)
}

fn icon(size: i32) -> usize {
    let Some(bytes) = image(MARK, size) else { return 0 };
    // SAFETY: one image of an .ico file (PNG or DIB), as an icon resource is.
    unsafe { CreateIconFromResourceEx(bytes, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR) }
        .map_or(0, |icon| icon.0 as usize)
}

/// Gives a top-level window the mark at both sizes Windows asks for. The
/// icons are made once and live as long as the process.
pub fn put_on(hwnd: *mut std::ffi::c_void) {
    static ICONS: OnceLock<(usize, usize)> = OnceLock::new();
    if hwnd.is_null() {
        return;
    }
    // SAFETY: plain metric reads.
    let &(big, small) = ICONS.get_or_init(|| unsafe {
        (icon(GetSystemMetrics(SM_CXICON)), icon(GetSystemMetrics(SM_CXSMICON)))
    });
    for (kind, icon) in [(ICON_BIG, big), (ICON_SMALL, small)] {
        if icon != 0 {
            // SAFETY: a window of this process and an icon that outlives it.
            unsafe {
                SendMessageW(
                    HWND(hwnd),
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon as isize)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_has_an_image_for_each_size_windows_asks_for() {
        for (size, png_side) in [(16, 16), (20, 20), (30, 32), (32, 32), (40, 40), (300, 256)] {
            let bytes = image(MARK, size).expect("an image");
            assert_eq!(&bytes[..4], b"\x89PNG", "{size}");
            let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            assert_eq!(width, png_side, "{size}");
        }
        assert_eq!(image(&MARK[..20], 32), None);
        assert_eq!(image(b"", 32), None);
    }
}
