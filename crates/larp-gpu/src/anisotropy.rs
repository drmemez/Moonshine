//! `LARP_ANISOTROPY=2|4|8|16`: anisotropic filtering of at least that many
//! samples on the samplers the title makes (`CreateSampler` and
//! `CreateSamplerX`). Graphics drivers no longer force it for Direct3D 12
//! titles, so this is the only place it can be raised. Unset, 0 or anything
//! else: the title's own filtering, the descriptor untouched.
//!
//! A sampler that minifies linearly between mips (trilinear, or bilinear with
//! a point mip) becomes anisotropic; one already anisotropic keeps the larger
//! of its own count and the switch's. Kept as the title made them, as
//! [`crate::mip_bias`] keeps them: comparison and minimum/maximum samplers,
//! samplers with a flat LOD range (nothing to filter between) and samplers
//! that minify by point. Static samplers in root signatures belong to the
//! pipelines and are not touched, so the switch never changes a pipeline.
//!
//! Once, after 512 samplers, one INFO line counts what was changed and the
//! counts the title asked for, for comparing runs with and without it.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;

pub(crate) const SWITCH: &str = "LARP_ANISOTROPY";

const ANISOTROPIC: i32 = 0x55;
const SUMMARY_SAMPLERS: u64 = 512;

fn parse(value: Option<&str>) -> u32 {
    match value.map(str::trim) {
        Some("2") => 2,
        Some("4") => 4,
        Some("8") => 8,
        Some("16") => 16,
        _ => 0,
    }
}

fn level() -> u32 {
    static LEVEL: OnceLock<u32> = OnceLock::new();
    *LEVEL.get_or_init(|| {
        let level = parse(std::env::var(SWITCH).ok().as_deref());
        if level > 0 {
            tracing::info!("{SWITCH}: at least {level}x anisotropic filtering on the title's samplers");
        }
        level
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Kept,
    /// Already anisotropic at this count or more.
    Enough,
    Raised,
    Converted,
}

fn apply(mut desc: D3D12_SAMPLER_DESC, level: u32) -> (D3D12_SAMPLER_DESC, Verdict) {
    let filter = desc.Filter.0;
    let reduction = (filter >> 7) & 3;
    let anisotropic = filter & 0x40 != 0;
    let linear_min = filter & 0x10 != 0;
    if level == 0 || reduction != 0 || desc.MinLOD >= desc.MaxLOD || !(anisotropic || linear_min) {
        return (desc, Verdict::Kept);
    }
    if anisotropic {
        if desc.MaxAnisotropy >= level {
            return (desc, Verdict::Enough);
        }
        desc.MaxAnisotropy = level;
        return (desc, Verdict::Raised);
    }
    desc.Filter = D3D12_FILTER(ANISOTROPIC);
    desc.MaxAnisotropy = level;
    (desc, Verdict::Converted)
}

static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// The title's own anisotropy on the samplers it filters that way: 1, 2, 4, 8, 16 and above.
static ASKED: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
static SUMMARISED: AtomicBool = AtomicBool::new(false);

fn note(own: &D3D12_SAMPLER_DESC, verdict: Verdict) {
    COUNTS[verdict as usize].fetch_add(1, Relaxed);
    if own.Filter.0 & 0x40 != 0 {
        let bucket = (own.MaxAnisotropy.clamp(1, 16).ilog2() as usize).min(4);
        ASKED[bucket].fetch_add(1, Relaxed);
    }
    let seen: u64 = COUNTS.iter().map(|count| count.load(Relaxed)).sum();
    if seen >= SUMMARY_SAMPLERS && !SUMMARISED.swap(true, Relaxed) {
        let [kept, enough, raised, converted] = COUNTS.each_ref().map(|count| count.load(Relaxed));
        let asked = ["1x", "2x", "4x", "8x", "16x"]
            .iter()
            .zip(&ASKED)
            .map(|(label, count)| format!("{label}: {}", count.load(Relaxed)))
            .collect::<Vec<_>>()
            .join(", ");
        tracing::info!(
            "{SWITCH}: {seen} samplers; made anisotropic {converted}, raised {raised}, already enough {enough}, \
             kept {kept}; the title's own anisotropic samplers {asked}"
        );
    }
}

/// The sampler the title made, filtered at the switch's count or more. Off
/// (the default): `desc` as it came, at the cost of one `OnceLock` read.
pub(crate) fn adjust(desc: D3D12_SAMPLER_DESC) -> D3D12_SAMPLER_DESC {
    let level = level();
    if level == 0 {
        return desc;
    }
    let (out, verdict) = apply(desc, level);
    if !SUMMARISED.load(Relaxed) {
        note(&desc, verdict);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sampler(filter: i32, aniso: u32) -> D3D12_SAMPLER_DESC {
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER(filter),
            MaxAnisotropy: aniso,
            ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
            MinLOD: 0.0,
            MaxLOD: 13.0,
            ..Default::default()
        }
    }

    #[test]
    fn only_the_four_counts_turn_it_on() {
        for (value, level) in [(None, 0), (Some(""), 0), (Some("0"), 0), (Some("3"), 0), (Some("32"), 0),
            (Some("2"), 2), (Some(" 4 "), 4), (Some("8"), 8), (Some("16"), 16)] {
            assert_eq!(parse(value), level, "{value:?}");
        }
    }

    #[test]
    fn linear_minification_between_mips_becomes_anisotropic() {
        // Trilinear, and bilinear with a point mip.
        for filter in [0x15, 0x14] {
            let (out, verdict) = apply(sampler(filter, 1), 16);
            assert_eq!((out.Filter.0, out.MaxAnisotropy, verdict), (ANISOTROPIC, 16, Verdict::Converted));
        }
    }

    #[test]
    fn an_anisotropic_sampler_keeps_the_larger_count() {
        let (out, verdict) = apply(sampler(ANISOTROPIC, 4), 16);
        assert_eq!((out.MaxAnisotropy, verdict), (16, Verdict::Raised));
        let (out, verdict) = apply(sampler(ANISOTROPIC, 16), 8);
        assert_eq!((out.MaxAnisotropy, verdict), (16, Verdict::Enough));
    }

    #[test]
    fn comparison_min_max_point_and_flat_samplers_stay_as_the_title_made_them() {
        let comparison = sampler(0x95, 1);
        let minimum = sampler(0x115, 1);
        let maximum = sampler(0x195, 1);
        let point = sampler(0x00, 1);
        let point_min_linear_mag = sampler(0x04, 1);
        let mut flat = sampler(0x15, 1);
        flat.MaxLOD = 0.0;
        for desc in [comparison, minimum, maximum, point, point_min_linear_mag, flat] {
            let (out, verdict) = apply(desc, 16);
            assert_eq!(verdict, Verdict::Kept, "{:#x}", desc.Filter.0);
            assert_eq!((out.Filter, out.MaxAnisotropy), (desc.Filter, desc.MaxAnisotropy));
        }
        assert_eq!(apply(sampler(0x15, 1), 0).1, Verdict::Kept);
    }
}
