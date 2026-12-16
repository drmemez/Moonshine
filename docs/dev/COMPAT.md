# COMPAT

The brief asks for minimum and recommended specs found by measurement, with expected FPS per preset for each GPU class. Nothing outside John's PC has been measured yet, and his only session so far ran at the game's 30 FPS cap. This page holds what the code requires, the measurements that exist, and how "Tuned for this PC" sorts hardware until measurements replace its guesses.

Last updated 2026-12-16.

## What the runtime needs

| Part | Requirement | Checked where |
|---|---|---|
| CPU | x86-64-v3 (AVX2, FMA, BMI1/2): Intel Core from Haswell (2013) on, AMD Zen and later; some Pentium and Celeron models lack AVX2. The runtime is built for it. | Launcher, before Play: "This build needs an x86-64-v3 CPU" with the missing features |
| GPU | Direct3D 12 at feature level 12.0, Shader Model 6.6, enhanced barriers | Runtime at start (`larp-gpu/src/host.rs`); the game does not start without them. The launcher's PC checks now ask the card for the first two before Play (Graphics card row, `gpuprobe.rs`); enhanced barriers only at start, since Windows' own Direct3D may not know them where the game's newer one does |
| GPU | Resource Binding Tier 3 (descriptor indexing) and 32-lane waves | Upstream README's requirements |
| GPU | DirectX Raytracing 1.1: GeForce RTX 20, Radeon RX 6000, Intel Arc or newer. Upstream reads the game's exit code 78 as a card without it, and below tier 1.1 the runtime turns its own ray tracing off | Launcher's PC checks: "No hardware ray tracing" (fix needed) at tier 0, a warning at tier 1.0 |
| GPU, optional | Mesh shaders at Shader Model 6.6 for the translated mesh shaders (without them some objects can be missing) | Runtime, logged at start |
| Video memory | Under 7.5 GB the launcher treats any card as entry class; under 9.5 GB at most mainstream | `launcher/src/pc-tier.ts` |
| Storage | An SSD: the game streams the city from disk while you play | Launcher's PC checks (Game drive) |
| Windows | Hardware-accelerated GPU scheduling, a pagefile, the main display at its highest refresh rate, a power plan that is not Power saver | Launcher's PC checks |

## Measurements so far

| PC | Settings | Scene | Average or median | 1% low | Source |
|---|---|---|---|---|---|
| RTX 3070 8 GB, Ryzen 5 7600 (6 cores, 12 threads) | Series S preset, 1920x1080, DLSS Quality, hardware ray tracing on, no frame generation | City, 120 s | 30.4 FPS median | 23.4 FPS | Upstream README (VODKA 0.4.0) |
| same | same | Prologue | 47.0 FPS median | 36.2 FPS | Upstream README |
| RTX 5080 16 GB, Ryzen 9 9950X3D (16 cores, 32 threads) | John's settings, the game's 30 FPS cap | World | 30 FPS, capped | n/a | BASELINE.md |

Upstream's figures are theirs, from an older version, and on one PC; they are here because they are the only uncapped numbers that exist. They say a mid-range PC (a 2020 graphics card with a 2023 six-core CPU) runs the city at about the game's default 30. Whether John's PC reaches 120 in the city, and whether the game's own CPU work allows it on any PC, is what TESTPLAN run 2 answers.

## How "Tuned for this PC" sorts hardware

From `launcher/src/pc-tier.ts`. These classes are rough raster guesses, not measurements, and are the first thing measurements will replace.

| GPU class | Cards by name | By video memory when the name is not listed | Highest cap offered |
|---|---|---|---|
| 3, enthusiast | RTX 5090, 5080, 5070 Ti, 4090, 4080; RX 9070 XT, 7900 XT(X) | none | 120 |
| 2, high end | RTX 5070, 4070, 3090, 3080; RX 9070, 7900 GRE, 7800, 6950/6900, 6800 | 16 GB or more | 120 |
| 1, mainstream | RTX 5060, 5050, 4060, 4050, 3070, 3060, 2080, 2070; RX 9060, 7700, 7600, 6750/6700, 6650/6600; Arc B570/B580, A750/A770 | 10 GB or more | 60, because of upstream's 3070 figures above |
| 0, entry | everything else | less than 10 GB | 60 |

Laptop parts drop one class. A card with less than 7.5 GB of video memory is entry class whatever its name, and one with less than 9.5 GB is at most mainstream.

The CPU sets how high a cap is worth asking for, by threads: for Performance and Competitive, 16 or more allows 120, 12 or more 90, fewer 60. Each goal (Performance, Balanced, Quality, Quiet, Competitive, Cinematic, Battery) takes a preset from the GPU class, and as its cap the lower of the goal's cap for that CPU and the GPU class's highest; Quiet, Cinematic and Battery go lower still on weaker cards.

## Still to measure

1. John's PC at 120 and at 60 in the city (TESTPLAN runs 2 and 3): the first uncapped numbers for this build.
2. One run per GPU class, from anyone John chooses to share the build with, using `bench.ps1` and the same route. Until then the classes and caps above stay guesses, and this page will not list expected FPS.
