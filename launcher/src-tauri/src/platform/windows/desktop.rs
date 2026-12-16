use anyhow::{Context, Result};
use std::{ffi::OsStr, path::PathBuf};

pub(crate) fn open(target: &OsStr) -> Result<()> {
    let explorer = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .context("The Windows folder could not be located")?
        .join("explorer.exe");
    super::command(explorer)
        .arg(target)
        .spawn()
        .context("Opening the target with Explorer")?;
    Ok(())
}

/// Asks WebView2 to give memory back while the launcher's window is
/// minimized, as it is while the game runs, and to stop once it is shown.
pub(crate) fn webview_memory(window: &tauri::Window) {
    use std::sync::atomic::{AtomicU8, Ordering};
    use tauri::Manager;
    use webview_core::Interface;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    // 0 not set yet, 1 normal, 2 low.
    static LEVEL: AtomicU8 = AtomicU8::new(0);
    let Ok(minimized) = window.is_minimized() else {
        return;
    };
    let level = if minimized { 2 } else { 1 };
    if LEVEL.swap(level, Ordering::Relaxed) == level {
        return;
    }
    let Some(webview) = window.app_handle().get_webview_window(window.label()) else {
        return;
    };
    let _ = webview.with_webview(move |webview| {
        let target = if minimized {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        // SAFETY: Tauri runs this on the WebView2 objects' own thread. A
        // runtime too old for the setting has no ICoreWebView2_19 and is left as it is.
        let _ = unsafe { webview.controller().CoreWebView2() }
            .and_then(|core| core.cast::<ICoreWebView2_19>())
            .and_then(|core| unsafe { core.SetMemoryUsageTargetLevel(target) });
    });
}

fn window_error_message(error: &str, runtime_available: bool) -> String {
    let mut message = format!("Moonshine could not open the launcher window.\n\n{error}");
    if !runtime_available {
        message.push_str(
            "\n\nThe launcher uses Microsoft Edge WebView2 to display its interface. \
             Windows could not detect the runtime. Install or repair the Evergreen WebView2 Runtime, \
             then reopen the launcher.\n\nhttps://developer.microsoft.com/en-us/microsoft-edge/webview2/",
        );
    }
    message
}

fn show_window_error(error: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};

    let message = window_error_message(error, tauri::webview_version().is_ok());
    // The webview failed to open, so there is no parent window or web UI to show this error.
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("Moonshine Launcher"),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[test]
fn webview_guidance_only_appears_when_runtime_detection_fails() {
    let missing = window_error_message("window creation failed", false);
    assert!(missing.contains("window creation failed"));
    assert!(missing.contains("Evergreen WebView2 Runtime"));
    let other = window_error_message("access denied", true);
    assert!(other.contains("access denied"));
    assert!(!other.contains("WebView2"));
}

pub(crate) fn startup_error(app: &tauri::AppHandle, message: String) {
    show_window_error(&message);
    app.exit(1);
}
