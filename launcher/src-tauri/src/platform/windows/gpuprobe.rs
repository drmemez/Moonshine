//! What the game's graphics card can do, asked once per launcher run.
//!
//! The question is put to a short-lived copy of the launcher (`--probe-gpu`),
//! so the graphics driver is never loaded into the launcher itself and a
//! driver that hangs cannot hang it. The copy asks the same card the checks
//! name, the first hardware adapter in high-performance order, and prints one
//! line of JSON.

use crate::pcsetup::Status;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const FLAG: &str = "--probe-gpu";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PATIENCE: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Caps {
    /// A Direct3D 12 device at feature level 12_0 could be made.
    pub device: bool,
    /// The highest shader model up to 6.6, as `D3D_SHADER_MODEL` (0x66 is 6.6).
    /// None when this Windows' own Direct3D does not know 6.6 yet: the game
    /// brings a newer one, so that says nothing about the card.
    pub shader_model: Option<i32>,
    /// `D3D12_RAYTRACING_TIER`: 0 none, 10 tier 1.0, 11 tier 1.1.
    pub ray_tracing: Option<i32>,
}

pub(crate) const NO_DIRECT3D: &str = "Direct3D 12 does not start on this card. The game needs a DirectX 12 card with a current driver.";
pub(crate) const NO_RAY_TRACING: &str = "No hardware ray tracing. The game needs DirectX Raytracing: a GeForce RTX 20, Radeon RX 6000, Intel Arc or newer card.";
pub(crate) const OLD_SHADER_MODEL: &str =
    "The driver offers no Shader Model 6.6. Update the graphics driver.";
pub(crate) const RAY_TRACING_1_0: &str = "Ray tracing 1.0 only: the game needs DirectX Raytracing 1.1. Update the graphics driver and Windows.";

/// What the checks add to the graphics card's row, worst first.
pub(crate) fn note(caps: Caps) -> Option<(Status, &'static str)> {
    if !caps.device {
        Some((Status::Bad, NO_DIRECT3D))
    } else if caps.ray_tracing == Some(0) {
        Some((Status::Bad, NO_RAY_TRACING))
    } else if caps.shader_model.is_some_and(|model| model < 0x66) {
        Some((Status::Bad, OLD_SHADER_MODEL))
    } else if caps.ray_tracing.is_some_and(|tier| tier < 11) {
        Some((Status::Warn, RAY_TRACING_1_0))
    } else {
        None
    }
}

pub(crate) fn requested() -> bool {
    std::env::args_os().nth(1).is_some_and(|arg| arg == FLAG)
}

/// The copy's side: ask the card and print the answer.
pub(crate) fn answer() {
    let Some((adapter, _)) = super::checks::hardware_adapters().into_iter().next() else {
        return;
    };
    if let Ok(line) = serde_json::to_string(&ask(&adapter)) {
        let _ = writeln!(std::io::stdout(), "{line}");
    }
}

fn ask(adapter: &windows::Win32::Graphics::Dxgi::IDXGIAdapter1) -> Caps {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::{
        D3D_SHADER_MODEL_6_6, D3D12_FEATURE_D3D12_OPTIONS5, D3D12_FEATURE_DATA_D3D12_OPTIONS5,
        D3D12_FEATURE_DATA_SHADER_MODEL, D3D12_FEATURE_SHADER_MODEL, D3D12CreateDevice,
        ID3D12Device,
    };

    let mut device: Option<ID3D12Device> = None;
    // SAFETY: a live hardware adapter; the device is written before the call returns.
    let made = unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_12_0, &mut device) };
    let Some(device) = device.filter(|_| made.is_ok()) else {
        return Caps::default();
    };
    let mut model = D3D12_FEATURE_DATA_SHADER_MODEL {
        HighestShaderModel: D3D_SHADER_MODEL_6_6,
    };
    // SAFETY: each query is given a struct of its own size.
    let shader_model = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_SHADER_MODEL,
            (&raw mut model).cast(),
            size_of_val(&model) as u32,
        )
    }
    .ok()
    .map(|()| model.HighestShaderModel.0);
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    // SAFETY: as above.
    let ray_tracing = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS5,
            (&raw mut options).cast(),
            size_of_val(&options) as u32,
        )
    }
    .ok()
    .map(|()| options.RaytracingTier.0);
    Caps {
        device: true,
        shader_model,
        ray_tracing,
    }
}

/// The launcher's side: the card's answer. None when the copy could not
/// start, said nothing, or took longer than 15 seconds. An answer is kept for
/// the launcher's run; no answer is asked again, but not sooner than a minute
/// later, so a driver that hangs costs one wait per minute and not per check.
pub(crate) fn caps() -> Option<Caps> {
    static LAST: Mutex<(Option<Caps>, Option<Instant>)> = Mutex::new((None, None));
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let (Some(caps), _) = *last {
        return Some(caps);
    }
    if let (None, Some(failed)) = *last
        && failed.elapsed() < RETRY
    {
        return None;
    }
    let answer = ask_a_copy();
    if answer.is_none() {
        eprintln!("Graphics card check: the probe gave no answer");
    }
    *last = (answer, Some(Instant::now()));
    answer
}

fn ask_a_copy() -> Option<Caps> {
    let mut child = Command::new(std::env::current_exe().ok()?)
        .arg(FLAG)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let deadline = Instant::now() + PATIENCE;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    // One short line: it fits the pipe, so the copy never waited on this read.
    let mut text = String::new();
    child.stdout.take()?.read_to_string(&mut text).ok()?;
    parse(&text)
}

fn parse(text: &str) -> Option<Caps> {
    serde_json::from_str(text.lines().next()?.trim()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_round_trips_and_junk_is_no_answer() {
        let caps = Caps {
            device: true,
            shader_model: Some(0x66),
            ray_tracing: Some(11),
        };
        let line = serde_json::to_string(&caps).unwrap();
        assert_eq!(line, r#"{"device":true,"shaderModel":102,"rayTracing":11}"#);
        assert_eq!(parse(&format!("{line}\r\n")), Some(caps));
        assert_eq!(parse(""), None);
        assert_eq!(parse("not json"), None);
    }

    #[test]
    fn notes_name_the_first_thing_the_game_would_miss() {
        let ready = Caps {
            device: true,
            shader_model: Some(0x66),
            ray_tracing: Some(11),
        };
        assert_eq!(note(ready), None);
        // A Windows that cannot say either way is no reason to warn.
        assert_eq!(
            note(Caps {
                shader_model: None,
                ray_tracing: None,
                ..ready
            }),
            None
        );
        assert_eq!(note(Caps::default()), Some((Status::Bad, NO_DIRECT3D)));
        assert_eq!(
            note(Caps {
                ray_tracing: Some(0),
                shader_model: Some(0x65),
                ..ready
            }),
            Some((Status::Bad, NO_RAY_TRACING))
        );
        assert_eq!(
            note(Caps {
                shader_model: Some(0x65),
                ..ready
            }),
            Some((Status::Bad, OLD_SHADER_MODEL))
        );
        assert_eq!(
            note(Caps {
                ray_tracing: Some(10),
                ..ready
            }),
            Some((Status::Warn, RAY_TRACING_1_0))
        );
    }

    #[test]
    fn this_pcs_card_answers_in_process() {
        let (adapter, _) = super::super::checks::hardware_adapters()
            .into_iter()
            .next()
            .expect("a hardware adapter");
        let caps = ask(&adapter);
        assert!(caps.device);
        assert!(caps.ray_tracing.is_some());
    }
}
