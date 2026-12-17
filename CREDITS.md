# Credits

Moonshine is licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE)). It began as a fork of
[VODKA](https://github.com/skuza-oss/vodka) by skuza and carries forward the work of every project and
contributor below. Third-party source keeps its upstream notices. Each binary release is published with
the complete corresponding source for that exact build, including build scripts, shader sources and
the desktop app's sources ([GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6)).

## Projects and contributors

- **VODKA**, by skuza and contributors: the fork Moonshine started from (v0.7.6). [skuza-oss/vodka](https://github.com/skuza-oss/vodka).
- **VIctory**, by Marvisak and contributors, provides the original Xbox Series compatibility layer. [VIctory](https://github.com/Marvisak/VIctory).
- **XCL**, by ivall and contributors, served as a reference for title behavior. The resulting fixes were written in VIctory's code. [XCL](https://github.com/ivall/xcl).
- **[@frizzynero](https://github.com/nerofrizzy)** contributed the ideas and implementation behind the shader cache write fallback and opt-in sun-shadow tile packing adapted from [Whiskey v0.1.1](https://github.com/nerofrizzy/Whiskey/releases/tag/v0.1.1).
- **[oVolkra](https://github.com/skuza-oss/vodka/pull/991)** corrected the layout of 3D texture mip levels across depth blocks in VODKA and [LarpCity](https://github.com/larpcity/larp/pull/4123).
- **[wh0am-i](https://github.com/skuza-oss/vodka/pull/1314)** contributed the design for retaining warm pipeline lists across configurations.
- **[borxR](https://github.com/skuza-oss/vodka/pull/1324)** contributed save read size checks.
- **[YCX81](https://github.com/skuza-oss/vodka/pull/1327)** contributed diagnostics for fatal missing imports.
- **[CreativeNa](https://github.com/skuza-oss/vodka/issues/1323)** reported a compiler compatibility problem in two replacement shaders.
- **[VGLALALA](https://github.com/VGLALALA/vodka-rdna/pull/63)** identified five pixel shaders for the optional Radeon discard workaround.
- **[geektechniquestudios](https://github.com/larpcity/larp/pull/2998)** developed the fog tile bounds fix, ported by **[rinsrevenge](https://github.com/skuza-oss/vodka/pull/404)**.
- **Darner**, by TrustNo1 and contributors, provided mouse and keyboard bindings, 1:1 mouse look, map and menu hooks, and post-processing shader and hook strips (`depth_of_field`, `vignette`, `aim_vignette`, `dark_edges`, originally by way of VIda and ZiZc3's VI-Patch), ported from `v2026.12.04.01`. [Darner](https://git.gtahub.st/TrustNo1/Darner).
- **larp (CNF build)** and its contributors provided the source base VODKA forked. [CNF-larp-GTA-6](https://github.com/roystonfernz21/CNF-larp-GTA-6).
- **Community Enhanced larp** (`gamingwithhomie/larp`) and its contributors provided correctness, stability, performance and screen-effect work (save recovery, indirect-record validation, BC7 dictionary decoding, GPU buffer sync and readback, the `Wait32BitValueX` mask, the Chapter 1 hang fix, upload deduplication, VRAM, ray tracing and query optimizations, and PR #591's screen-effect wiring). [gamingwithhomie/larp](https://github.com/gamingwithhomie/larp).
- **Save Garage**, by NotHGM (GPL-3.0 with additional terms), is the save editing engine behind the save editor, bundled in modified form in `third_party/save-garage` with its NOTICE and CREDITS. Based on Save Garage by NotHGM (https://github.com/NotHGM/save-garage); this modified version is not made or supported by NotHGM.
- **ViceHook**, by 0x000NULL (MIT), runs the in-game story moves under Saves → Story and missions → In the game. Moonshine does not bundle it: the app downloads the official 0.14.2 release from https://github.com/0x000NULL/vicehook on request, checks its SHA-256 and copies its LICENSE and NOTICE next to it in the mods folder.
- **gta6-ps5-to-victory** (MIT) first documented the encrypted save container the editor reads and writes.
- **VI-Ultrawide**, by outcome, provides ultrawide and any-resolution support with a scaled HUD (v0.1.9, built in as `crates/larp-ultrawide`). [outcome/VI-Ultrawide](https://github.com/outcome/VI-Ultrawide).
- **Universal MFG-Unlocker** (`dashdogy/MFG-Unlocker`), downloaded on request with pinned SHA-256 verification, enables Streamline DLSS Frame Generation on RTX 20/30/40 cards. [dashdogy/MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker).
- **OceanDrive**, by SpaYco and contributors (GPL-3.0), provided asynchronous depth-tested, depth-only, shadow and quad-mask pipeline compilation, slow pipeline stall diagnostics, the Series S native TAAU upscaler fallback and the automatic NVIDIA shader-heap profile setup. [OceanDrive](https://oceanport.site/SpaYco/OceanDrive).
- **Upstream `larpcity/larp`** contributors (GPL-3.0-or-later) provided dozens of CPU, GPU, DXR, shader and correctness improvements (including `#930`, `#1017`, `#1092`, `#1127`, `#1140`, `#1400`, `#1403`, `#1418`, `#1432`, `#1436`, `#1437`, `#1444`, `#1447`, `#1459`, `#1465`, `#1477`, `#1526`, `#1549`, `#1585`, `#1640`, `#1679`, `#1684`, `#1700`, `#1712`, `#1713`, `#1716`, `#1717`, `#1719`, `#1735`, `#1755`, `#1769`, `#1774`, `#1818`, `#1820`, `#1837`, `#1860`, `#1864`, `#1874`, `#1965`, `#2458`, `#3096`, `#3121`, `#3145`, `#3251`, `#3531`). [larpcity/larp](https://github.com/larpcity/larp).
- **GIMZZY** (`GimzzyLarpSrcV3.0.0`, GPL-3.0-or-later) provided the audio crackling fixes (MMCSS "Pro Audio" with time-critical priority, MXCSR FTZ and DAZ denormal flushing, a 60 ms XMA decode-ahead buffer, pooled XMA and Opus buffers, non-blocking refill, a 50 ms dry hold), RAM and VRAM leak and settle-hitch fixes (the NVIDIA DXCache working-set trimmer, `sweepfree`, `cardwait`, the placed-view shape ring and descriptor normalization), GPU overlap and ray tracing improvements (`sendprep`, `placeline`, `cullfirst`, `LARP_RT_FAST_TRACE`) and `larp-shader` passes (`meshexact`, `interphigh`, `f16native`).
- **DropItLikeItsHot** (`RicerBoy/DropItLikeItsHot`), **MiniXS** (`Androtim/MiniXS`) and **Boxon** (`CaullenOmdahl/Boxon`), all GPL-3.0-or-later, provided `LARP_FILLED_LEVELS` (`#764`), the `descriptor::remake` and `with_host_or_pending` fixes (`#469`, `#471`), address-striped `watch.rs` with 4 KiB dirty tracking and 2 MiB `cold_skip`, the hybrid spin-sleep frame limiter and the dynamic MMCSS "Games" worker boost (`MiniXS #482`).
