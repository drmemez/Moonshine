# Architecture

Internal notes on how the VODKA baseline (branch `main`) runs the Xbox
Series build of the title on Windows. Everything here is read from the code; paths are
relative to the repository root and line numbers are as of this branch. Items marked
**Uncertain** could not be settled from the code alone. Graphics is covered in
`docs/dev/GRAPHICS.md` and only touched here where other subsystems depend on it.

## 0. Map of the code

| Crate / app | Role |
|---|---|
| `apps/larp` | `moonshine-runtime.exe`. CLI (`main.rs`), the run sequence (`run.rs`), title-code hooks (`hooks.rs`, `subrender.rs`, `pieces.rs`, `mips.rs`, `copyback.rs`, `heap_events.rs`, `weather.rs`, `rain.rs`), native mod loader (`mods.rs`), offline shader tools (`translate/`). |
| `crates/larp-loader` | Prepares and maps the title's PE images, binds imports, TLS fix-up, starts the entry point, thread notices, code patching primitives (`detour.rs`, `callhook.rs`, `after.rs`, `relocate.rs`, `replay.rs`), Zen 2 instruction emulation (`console_insn.rs`), crash reporting (`crash.rs`). |
| `crates/larp-pe` | PE32+ parsing (`ImageInfo`: sections, imports, delay imports, TLS, relocations). |
| `crates/larp-hle` | Replacements for the console's system libraries (`modules/`), the import resolver and host pass-through policy, plus game-specific runtime features (settings menu, mouse look, native actions, vehicle camera, population). |
| `crates/larp-gpu` | Console D3D12 device on top of desktop D3D12; also owns card-memory budgeting, frame pacing, the streaming allocator and the title-memory write tracking. |
| `crates/larp-shader` | Console shader binaries to DXIL. |
| `crates/larp-game` | Per-build tables for the title: build identity, hook offsets and byte signatures, the settings block layout, button prompts. |
| `crates/larp-formats` | XMA2 decoder, BCPack decoder (wraps `fast-bcpack`), texture layouts, Scaleform GFx/ABC. |
| `crates/larp-opus`, `crates/larp-deflate` | Vendored libopus 1.5.2 and libdeflate 1.27, built from source. |
| `crates/larp-core` | Paths/config (`config.rs`), logging, env switch parsing, the "no game data in the repo" policy. |
| `crates/larp-ultrawide` | Vendored VI-Ultrawide v0.1.9: in-memory any-resolution/aspect patches. |
| `crates/larp-pipeline`, `crates/larp-tracy` | Content-addressed conversion cache; Tracy profiler zones. |
| `launcher/` | Tauri launcher (`src-tauri` Rust backend, `src` TypeScript UI). Starts `moonshine-runtime.exe` as a child process. |

The title executable is `game_scarlett_master.exe` (`launcher/src-tauri/src/config.rs:11`),
title id `7952987A` (`launcher/src-tauri/src/settings.rs:151`). The only build with tables
is "Series X 1.0.2.1", BLAKE3 `b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93`
(`crates/larp-game/src/lib.rs:37`, `crates/larp-game/src/hooks.rs:1284`). Hook comments use
the preferred base `0x140000000`.

## 1. Process and loading

### 1.1 Entry point (`apps/larp/src/main.rs`)

- Global allocator is mimalloc v3 (`main.rs:33-35`), tuned in `tune_allocator()` (`main.rs:66`):
  purge delay 200 ms, commit-on-demand. Only Rust allocations use it; the title's CRT
  `malloc` stays on the host heap (ucrtbase is passed through, see 1.5).
- The binary is built for x86-64-v3 and embeds the marker `VODKA-CPU:x86-64-v3;` and
  `VODKA-BUILD-ID:<id>;` for the launcher and release scripts (`main.rs:77`, `main.rs:276`).
- Subcommands (`main.rs:90-236`): `run`, `inspect`, `census`, `lib-exports`, `shader-info`,
  `translate`, `prepare-shaders`, `config`, `nvprofile`, and `replay`/`replay-tables`
  behind the `replay` feature. Only `run` starts the game.
- `run` options: `--execute` (without it the image is mapped and bound, then the process
  stops), `--console series-x|series-s` (default Series X), `--stream-budget MB`,
  `--card-budget MB`, `--unimplemented trap|zero`, `--strict` (no host pass-through),
  and title arguments after `--`.
- With `--execute`, `mods::start_ultrawide()` and `mods::load_mods()` run before
  anything is mapped (`main.rs:356-358`). `load_mods` `LoadLibraryW`s every `.dll`/`.asi`
  in `mods\` beside `moonshine-runtime.exe` and in `LARP_MODS_DIR` (`apps/larp/src/mods.rs`).

### 1.2 The run sequence (`apps/larp/src/run.rs`, `run()` at line 10), in order

1. `lifecycle::wait_for_previous()` (25): a relaunched title waits for the old process.
2. Read the exe, `larp_loader::prepare()` (28), hash it, `larp_game::identify()` (30).
3. For the known build only, `gi_ultra::repair` patches a GI range table in the
   prepared bytes before mapping (37-46).
4. Cache wiring: shader/pipeline cache (48), replacement shaders (50), DirectStorage
   decoded-result store (52).
5. `larp_loader::load()` maps the prepared copy (53). Watchdog heartbeat address is
   registered for this build (56-58, see 1.10).
6. Runtime state: `set_main_image`, `set_image_path`, `kernel::set_title_args` (65-67).
7. Read `MicrosoftGame.config` beside the exe for title id, store id and persistent
   storage quota (`runtime::Title::from_manifest`, `crates/larp-hle/src/runtime.rs:100`).
8. Mount `G:` = game folder, `T:` = `<data>/<TITLEID>/temp` (92-94).
9. Console model (`larp_hle::console::set`, 96) and card budget (`cardmem::ask`, 101).
10. Map title DLLs the exe imports (`load_title_dlls`, 102), then bind imports of every
    DLL and of the exe (128-132).
11. `xmem::reserve_low4g_cushion()` (139), sleep inhibit (`SetThreadExecutionState`,
    155-167), prompt hook from `LARP_PROMPTS`/`bindings.ini` (171-248), DualSense triggers (252).
12. `placement::start()` (261) before any thread starts; `settings::load()` (263);
    crash handlers (264-272); `use_console_timers()` (275).
13. Title-code hooks, in a fixed order (281-326): recording threads first (they re-aim
    instructions at moved arrays; a detour's copied instructions would not follow), then BVH builder, constant uploads,
    fence wait, audio, capacities, range allocator, pieces, stream pager, mips, streamed
    finals, mouse look, game clock, vehicle, native actions, render phases, Reflex,
    descriptor tables, write-combined heap, upscaler (`dlss()`, 396),
    `require_gameplay_device()` (309), then the remaining gameplay/visual hooks.
14. `set_title_dll_loader` (335) for DLLs the title loads itself later.
15. `spawn_main()` (339), join, `lifecycle::drain_saves()` (345).

### 1.3 Preparing the image (`crates/larp-loader/src/prepare.rs`)

`prepare()` (line 44) makes a patched copy that the Windows loader can map without running
anything:

- sets `IMAGE_FILE_DLL`, clears `AddressOfEntryPoint`, checksum and `FORCE_INTEGRITY`;
- shrinks the import directory to its null terminator (an empty import table is kept so
  Windows still assigns static TLS) and clears the bound-import directory;
- zeroes the TLS callback pointer and turns that field's base relocation into
  `IMAGE_REL_BASED_ABSOLUTE` so a rebase does not resurrect it;
- parses the original into `ImageInfo` (imports, delay imports, TLS, entry RVA, stack
  reserve) and hashes it (`original_hash`, BLAKE3 of the unmodified file = build identity).

### 1.4 Mapping and relocation (`crates/larp-loader/src/windows.rs`)

`load()` (55) writes the copy to `<cache>/images/larp-image-<16 hex>.dll` (only if changed)
and maps it with `LoadLibraryExW`. **Relocation is done by the Windows loader**, as for
any DLL; nothing in the runtime applies base relocations itself. The image is therefore a
real module: debuggers, profilers, stack walks and unwind tables see it. After mapping,
for an exe: `tls::redirect` (1.7) and `console_insn::patch_clzero_loops` (1.9).

`load_title_dlls()` (103) walks the exe's imports and delay imports and maps each DLL that
exists in the game folder and is not served by the runtime or the host (`run.rs:508`
`title_dll`), dependencies first, through the same prepare/load path. Examples seen in the
code: `XboxBvhBuilder.dll`, `amd_fidelityfx_loader_xbox.dll`.

DLLs the title loads at run time go through `kernel::LoadLibraryEx*` ->
`runtime::load_title_dll` -> `LateDlls::load` (`run.rs:529`), which maps, binds and runs
`DllMain` under `LoaderLock` (`run.rs:605`), a re-entrant one-owner lock that mimics the
Windows loader lock, and unmaps on `DllMain` failure.

### 1.5 Binding imports

`LoadedImage::bind_imports()` (`windows.rs:229`) fills every IAT slot, delay-load slots
included (so the title's own delay-load helper never runs). The resolver chain is
`WithTitleDlls { inner: HleResolver, dlls }`:

1. `HleResolver::resolve` (`crates/larp-hle/src/lib.rs:106`): `registry::lookup(dll, name)`
   over `modules::all()`; a module matches by DLL name pattern (trailing `*` = prefix) and
   then by exact export name (`#n` for ordinals).
2. If no module exports that name: `HostPolicy::resolve` (`crates/larp-hle/src/host.rs`),
   which `LoadLibraryExA(..., LOAD_LIBRARY_SEARCH_SYSTEM32)`s the host DLL and
   `GetProcAddress`es it, only for allow-listed DLLs.
3. Else exports of the title's own mapped DLLs.
4. Else a 32-byte generated stub (`thunks.rs`) that logs `dll!symbol` and, by policy,
   traps (default: log, break into a debugger, abort) or returns 0.

Because lookup is per export name, a module that "serves" `kernel32.dll` only overrides the
names it lists; all other kernel32 imports go to the host. `BindReport` prints counts per provenance (`hle`, `host`, `title`, `missing`). After binding,
`LoadedImage::hook_import()` (`windows.rs:305`) can swap a single slot (used for the BVH
builder and FidelityFX imports, `run.rs:357`, `run.rs:396`).

At run time the title's `GetProcAddress` / `LoadLibrary` also go through `kernel.rs`:
runtime-served DLLs (e.g. `xgameruntime.dll`) return a pseudo handle (the address of the
`HleModule`), title DLLs return the mapped image, allow-listed host DLLs go to the host, and
any other DLL is refused with `ERROR_MOD_NOT_FOUND` (`kernel.rs:369` `find_module`).
`GetProcAddress` on a host module still returns the runtime's override when one exists
(`host_override`, `kernel.rs:185`), so the network guard and path rewriting cannot be
bypassed by name lookup.

**Host pass-through list** (`host.rs`, `HostPolicy::default`): `api-ms-win-core-*`,
`api-ms-win-eventing-*`, `api-ms-win-security-*`, `api-ms-win-crt-*`, `kernel32`,
`kernelbase`, `ntdll`, `ucrtbase`, `vcruntime140*`, `msvcp140*`, `ws2_32`, `bcrypt`,
`crypt32`, `ncrypt`, `winhttp`, `sspicli`, `cabinet`, `avrt`, `ext-ms-win-rtcore-ntuser-*`,
`api-ms-win-shcore-*`, `msvcp_win`, `ole32`, `advapi32`, `iphlpapi`, `dbghelp`,
`xaudio2_9`, `mfplat`, `mfreadwrite`.

**HLE modules** (`crates/larp-hle/src/modules/mod.rs:39`, `all()`):

| Module | DLLs served | Exports |
|---|---|---|
| `kernel` | kernel32, kernelbase, `api-ms-win-core-{libraryloader,localization,processthreads,debug,errorhandling}-*`, `api-ms-win-crt-runtime-*` | `GetModuleHandle*`, `GetModuleFileName*`, `LoadLibrary*`, `GetProcAddress`, `FreeLibrary`, `DisableThreadLibraryCalls`, `OutputDebugString*`, `exit`, `abort`, `terminate`, `TerminateProcess`, `SetUnhandledExceptionFilter`, `__p___argc/argv`, `GetUserDefaultLocaleName` |
| `files` | kernel32/kernelbase, `api-ms-win-core-file-*`, `-processenvironment-*`, ucrtbase, crt stdio/filesystem/time, msvcp140 | `CreateFile*`, `ReadFile`, `fread`, `fopen*`, `_wopen`, `_wstat64`, `FindFirstFile*`, `GetFileAttributes*`, `MoveFileExW`, `DeleteFile*`, `GetDiskFreeSpace*`, ... |
| `placement` | kernel32/kernelbase, `-processtopology-*`, `-processthreads-*` | `CreateThread`, `SetThreadGroupAffinity`, `SetThreadAffinityMask`, `SetThreadPriority`, `SetProcessPriorityBoost` |
| `waits` | kernel32/kernelbase, `api-ms-win-core-synch-*` | `Sleep` |
| `lifecycle` | `-psm-appnotify-*`, `ext-ms-win-rtcore-ntuser-window-*` | `RegisterAppStateChangeNotification`, `CreateWindowEx*` |
| `xmem` | xmem.dll | `XMemAlloc/Free(Default)`, `XMemVirtualAlloc/Query`, `XMem*PhysicalPages*`, `XMemGetWorkingSetStatistics`, `XMemTransferMemory` |
| `xgameruntime` | xgameruntime.dll | `XGameRuntimeInitialize`, `InitializeApiImpl*`, `QueryApiImpl`, `XErrorReport` (COM-style objects per area, see below) |
| `gameinput` | gameinput.dll | `#1` (GameInputCreate) |
| `d3d12x` | d3d12_xs.dll | `D3D12XboxCreateDevice`, `D3D12ConfigureVirtualMemoryX` (device lives in `larp-gpu`) |
| `xg` | xg_xs.dll | `XGCreateTextureComputer`, `XGSuggestSwizzleMode` |
| `audio` | acphal.dll | `AcpHal*`, `Apu*` heap |
| `apu` | xapu.dll | `XApu*` (Opus decode) |
| `dsp` | chad.dll | `XDsp*` (convolution reverb) |
| `dstorage` | xcrdapi.dll | `DStorageGetFactory` |
| `media` | mfplat.dll | `MFCreateSourceResolver` (local-file-only proxy) |
| `net` | ws2_32.dll, winhttp.dll | connect/send/bind/lookup and WinHttp connect/proxy functions (loopback only) |
| `xsystem` (device type) | advapi32, `api-ms-win-core-registry-*` | `RegOpenKey*`, `RegQueryValueExW`, `RegCloseKey` (answers the console model) |

`xgameruntime` (`modules/xgameruntime.rs`) serves area objects through `QueryApiImpl` by
(provider GUID, interface GUID): `xasync` (XTaskQueue/XAsync), `xuser` (one offline signed-in
user), `xsystem`, `xgame`, `storage` (persistent local storage), `xnetworking` (up but
reaching nothing), `xpackage` (installed, all chunks ready), `display`, `xgamesave`, `xstore`
(owned full game, add-ons only from `LARP_OWNED`), `xgameui` (host text-entry dialog),
`speech` (silent). Unknown slots log their offset.

### 1.6 Title process identity

- `GetModuleHandle(NULL)` and `GetModuleFileName(NULL)` return the title image and its
  original path, not `moonshine-runtime.exe` or the cache copy (`kernel.rs:17-80`).
- `__p___argc/__p___argv` return `[exe, title args...]` (`kernel.rs:436` `set_title_args`).
  The launcher passes `-skipToIIS` there when "Skip Intro" is on.
- **Uncertain:** `GetCommandLineW/A` are not overridden (host pass-through), so a title
  reading them sees `moonshine-runtime.exe run ... --execute ...`. The `--` doc comment (`main.rs:222`)
  says the title reads the whole command line; which API it uses is not visible here.
- `GetUserDefaultLocaleName` is overridden by `LARP_GAME_LANGUAGE` (`kernel.rs:541`).

### 1.7 TLS (`crates/larp-loader/src/tls.rs`)

An exe expects static TLS index 0 and reads its block as `mov r64, gs:[0x58]; mov r, [r]`
without consulting `_tls_index`. Mapped as a DLL it gets another index. `redirect()` (44)
reads the index the OS assigned; if non-zero it byte-scans every executable section for
`mov r64, gs:[0x58]` and rewrites each into `call thunk[reg]; nop4`, where the thunk
computes `&tls_array[index]`. The comment records 53,246 such sites in the title. The
image's `_tls_index` is then set to 0 for CRT code that does read it. `title_tls_index()`
exposes the index for other hooks (`subrender.rs`). TLS callbacks are detached in
`prepare()` and run by the loader itself after binding.

### 1.8 Starting the title and thread notices

`LoadedImage::spawn_main()` (`windows.rs:477`) spawns thread `title-main` with
`max(SizeOfStackReserve, 1 MiB)`, runs `placement::title_thread` first, `attach()`es each
title DLL (TLS callbacks + `DllMain(PROCESS_ATTACH)`), runs the exe's TLS callbacks, then
calls the original entry point. Because the mapped copies have no entry point, Windows sends them no thread notices.
`threads.rs` registers its own TLS callback in `moonshine-runtime.exe` (`.CRT$XLAV`, line 241) and
forwards `DLL_THREAD_ATTACH/DETACH` to every attached title image, honouring
`DisableThreadLibraryCalls`. At process exit (`atexit(detach_all)`) it ends all other
threads, sends `DLL_PROCESS_DETACH` in reverse order, with a 5 s watchdog
(`DETACH_DEADLINE`). Exit paths: the title's CRT `exit` is `kernel::exit` (`kernel.rs:246`): drains saves,
releases pads, saves the pipeline cache, then host `exit`. Closing the window runs the
console-style suspend (`lifecycle.rs`, `end_title`): suspend routines get up to a second,
then the process ends.

### 1.9 Code patching primitives (`crates/larp-loader`)

All are applied before `spawn_main`, compare the expected bytes first, and refuse
(leaving the code untouched) on mismatch:

- `detour()` (`detour.rs:82`): 5-byte `jmp` to a relay in a page within rel32 reach, with a
  trampoline of the displaced instructions (RIP-relative displacements fixed by caller-given
  offsets). No instruction decoder: the caller names the exact bytes.
- `replace()` (`detour.rs:225`): the function's entry jumps to ours for good.
- `patch()` (`detour.rs:297`): same-length byte replacement.
- `callhook.rs`: call-site / entry thunks that save volatile registers and call a Rust
  routine with the register block (ported from Darner).
- `after.rs` (`call_after`): run code after one call returns.
- `relocate.rs` `move_data()` (338): moves a static table out of `.data` to a block near the
  image and re-aims every RIP-relative reference (found by scanning and decoding with
  `iced-x86`; refuses if the reference count differs from the build table).
- `replay.rs`: re-runs render-state setters for slots added beyond the build's five.
- `console_insn.rs`: the title is compiled for Zen 2. `clzero`, `rdpru`, `monitorx`/`mwaitx`,
  `extrq`/`insertq`, `rdpid`, `clwb` are emulated from the vectored handler on hosts that lack
  them; on hosts without `CLZERO` the zeroing loops are statically rewritten into calls to a
  native zeroing thunk at map time (`patch_clzero_loops`, line 1131).
- `crash.rs`: vectored handler (names faulting module+RVA, calls `console_insn::emulate`
  at line 421), unhandled-exception filter, `crashes.log` in `<data>/<TITLEID>/`.

### 1.10 Build gating

- `larp_game::identify(hash)` (`crates/larp-game/src/lib.rs:90`) matches the full BLAKE3 hex.
- `larp_game::hooks::hooks(hash)` (`crates/larp-game/src/hooks.rs:2320`) returns the one
  `Hooks` table (`HOOKS`, line 1284) for that hash; every installer in `apps/larp/src/hooks.rs`
  and `crates/larp-hle` looks it up and does nothing (with a log line) for another hash;
  each also re-checks its entry bytes against the table before writing.
- Some modules compare against a `BUILD` constant directly (`larp-hle/src/mouselook.rs`,
  `gameclock.rs`), and `larp-loader/src/hooks.rs` checks the 16-hex prefix `b99f876b74d4a77f`
  for the watchdog heartbeat (`HEARTBEAT = 0x71b6338`).
- Some hooks are mandatory: `pieces::install`, `stream_pager`, `mips::install` and
  `copyback::install` return an error for an unknown build, so `run` stops. In practice only
  the 1.0.2.1 Series X executable can be played.

### 1.11 Hooks placed in the title (by area)

From `run.rs:281-326` and `apps/larp/src/hooks.rs` unless noted. All are hash-gated.

- Threads/scheduling: `subrender::recording_threads` (more recording threads, LPT phase
  scheduler, phase splits), `render_phases` (optional priority boost/profiling),
  `render_phases_create` (title waits for host pipelines before the world starts),
  `fence_wait` (title GPU fence wait replaced by `WaitOnAddress`, 25 ms safety timeout,
  `LARP_OPT_FENCE_WAIT=0` disables; also `watchdog_lock`), `range_allocator` (serialises a
  racy 16-bit allocator, #344), `reflex` (in-game tick and frame token for low-latency mode).
- Memory: `capacities` (write-combined heap size, alias pool pages, back-buffer budget,
  section 3), `bvh_memory` (ray-tracing structure memory), `stream_pager` (title pager
  replaced by the layer's allocator), `streamed_final`, `wcheap_final`, `view_pool_free`,
  `heap_events` (graphics heap write ranges), `pieces`, `mips`, `copyback`,
  `constant_uploads` (constant buffers allocated on 256 bytes of the transient pool).
- Graphics/visual: `global_tables`, `descriptor_tables`, `dlss()`/`upscaler_mode`
  (FidelityFX imports -> DLSS/FSR/XeSS), `camera_source`, `apply_denoiser_patches`
  (opt-in), `stream_band_choice`, `mip_counts`, `video_planes`, `turn_limit` (camera turn
  clamp NOPed), `aim_vignette`, `rain_height_range`, `weather::install`, `rain::install`,
  `gi_ultra::repair` (prepared bytes).
- Audio: `spatial_audio_init` (endpoint fallback, `larp-hle/src/spatial_fallback.rs`),
  `audio_mix_unlock` (one branch retargeted).
- Input/camera: prompt hook (`larp_game::prompts::hook::install`), DualSense triggers,
  `mouselook::install_for`, `native_actions::install_for`, `vehicle::install_for`,
  `first_person`.
- Gameplay/time: `gameclock::install_for` (engine clock for caps above 60),
  `population` (density getters scaled), `settings` (title settings apply/update),
  optional `parachute_guard` (`LARP_PARACHUTE_GUARD=1`).
- Outside the hook table: `larp-ultrawide` patches (ultrawide or unlisted resolution), mods.

## 2. Threading

### 2.1 Title threads

- `title-main` (`spawn_main`), and every thread a title image creates: `placement::CreateThread` (`modules/placement.rs:716`)
  wraps the start routine (`title_start`, 666), creates the host thread suspended when
  binding is active, binds it, then resumes it unless the title asked for suspended.
- Runtime threads that run title callbacks also call `placement::title_thread()` first:
  XTaskQueue thread-pool workers (`modules/xasync.rs:392` `Pool`, grows a worker whenever
  queued tasks exceed idle workers; workers are kept), serialized-queue threads, delayed
  completions, input callbacks, suspend routines.
- `title_thread()` (617) and `title_start` set MXCSR FTZ|DAZ "as on the console"
  (`console_float_mode`, 641; `LARP_DENORMALS=keep` disables) and bind the thread.
- The title's recording (sub-render) threads: 5 in the build (`apps/larp/src/subrender.rs:62`
  `BUILT`). The runtime moves the per-thread static arrays and raises the count to
  `clamp(effective_frame_threads / 2, 6, 8)` by default, or `LARP_SUBRENDER_WORKERS`
  (5 keeps the original; max 8 because a context's slot is one bit of a byte;
  `default_workers`, 4606). Async compute is turned off when threads are added.

### 2.2 Placement (`crates/larp-hle/src/modules/placement.rs`)

The module doc (lines 1-60) states the console layout: 8 cores x 2 SMT, 7 cores (14
logical processors, `CONSOLE_PROCESSORS = 14`, line 86) belong to the title, and the title
places threads only through `SetThreadGroupAffinity` with masks over those 14 numbers (the
five recording threads share processors 8-12). `LARP_CORES` modes:

- `fast` (default): picks the "better" cores (`better()`, 228): fastest efficiency class,
  and within it the largest-L3 domain (one CCD on multi-CCD parts if it can hold 14
  logical processors). Title threads, the layer's frame threads and audio workers are bound
  to that mask; the title's own masks are **dropped** (`SetThreadGroupAffinity` returns
  success and reports the thread's current affinity). Everything else (pipeline workers,
  writers, storage workers, driver threads) floats on all processors of the process.
  `SetThreadAffinityMask` from title images is also not passed on (753).
- `primary`: as `fast`, one SMT sibling per selected core.
- `title`: translate console processor k to host core k (all its SMT siblings), using the
  first 14 fastest-class cores; requires 14 such cores in one processor group, else no
  placement (`host_cores`, 769).
- `free`: nothing bound. The title's masks are still dropped: only `title` mode honours
  them (`SetThreadGroupAffinity`, 848).
- On hybrid CPUs with at least 4 spare slower cores, background decompression and in-world
  pipeline workers move to them (`LARP_BG_ECORES`, `bind_background_ecores`, 328).
- Processes with more than one processor group or a host that refuses topology queries get
  no placement.

### 2.3 Priorities and timers

- `SetThreadPriority` (985): requests below `TIME_CRITICAL` are capped at
  `ABOVE_NORMAL` when the effective pool is 12 logical processors or fewer
  (`title_priority_max`, 894; `LARP_TITLE_PRIORITY_MAX`). `TIME_CRITICAL` (the title's audio
  mixer) passes, gets EcoQoS disabled, optionally MMCSS "Pro Audio" (`LARP_AUDIO_MMCSS=1`).
- `SetProcessPriorityBoost(disable)` is ignored (`LARP_PRIORITY_BOOST=0` allows it).
- `runtime::use_console_timers()` (`crates/larp-hle/src/runtime.rs:196`): `timeBeginPeriod(1)`
  and process power-throttling opt-out (execution speed and timer resolution;
  `LARP_DISABLE_ECOQOS=0` keeps only the timer part). Comment: the title paces itself with
  ~4 ms waits per 5.3 ms mixer block.
- `Sleep` (`modules/waits.rs:13`) is a naked thunk that records the caller's RVA so frame
  waits can tell the render thread's end-of-frame poll from pool-exhaustion polls
  (`larp_gpu::framewaits`).
- Opt-in recording priority (`LARP_RECORD_PRIORITY`, `with_recording_priority`).

### 2.4 Core counts

- The runtime does **not** intercept processor-count queries (`GetSystemInfo`,
  `GetActiveProcessorCount`, `GetLogicalProcessorInformation*` are in
  `api-ms-win-core-sysinfo-*`, passed to the host). The title therefore sees the real host
  count. The comment on `Placed::AsItIs` (`placement.rs:807`) says the title builds its
  "all processors" mask from the host's own count.
- Fixed in the title: the 14-processor placement masks (neutralised by `fast`), and the
  5 recording threads (patched up to 8, not beyond).
- **Uncertain:** how the title sizes its general job/worker pool. Nothing in the runtime
  reads or patches it; whether it follows the host count or a console constant is not
  determinable from this repository.

### 2.5 Runtime-owned threads and pools

| Thread / pool | Where | Size |
|---|---|---|
| `larp-log` | `larp-core/src/logging.rs:190` | 1 |
| Pipeline workers `larp-pipelines-N` | `larp-gpu/src/pipeline/make.rs` `worker_count` (3211) | steady `clamp(3/4 * logical, 2, 24)`, menu-hold burst up to `clamp(logical, 2, 24)`; capped by RAM (`memory_cap` 3131: <=16 GB 4, <=24 GB 6, <=32 GB 8, <=64 GB 16, else 24), by free RAM (1.5 GiB per worker), and at 8 on AMD; `LARP_PIPELINE_WORKERS` |
| Deferred list translators `larp-list-N` | `larp-gpu/src/list/thin.rs` `threads_for` (1637) | 2 (<=6 logical or <=4 physical), 3 (<=8), else `min(logical/2, 8)`; `LARP_THIN_THREADS` |
| DirectStorage `dstorage N`, `dstorage burst N` | `larp-hle/src/modules/dstorage.rs:567-690` | `min(logical, RAM cap)` (RAM cap 4/6/12/16/24 by 16/24/32/64/more GB); primaries capped at 2 on <=12 logical, at the E-core count with >=4 E-cores; up to 2 low-priority burst helpers on small non-hybrids; `LARP_DSTORAGE_WORKERS` |
| `dstorage store` writer | `dstorage/store.rs:248` | 1 |
| XMA decoders `larp XMA decoder N` | `modules/audio.rs:1245` | 2 (fixed constant) |
| Opus `larp-apu-N`, convolution `larp-dsp-N` | `modules/apu/workers.rs:30` | Opus `clamp(logical/4, 1, 4)`, DSP `clamp(physical/8, 1, 2)` |
| XTaskQueue pool | `modules/xasync.rs:392` | grows on demand |
| Input: SDL thread, PlayStation scan + per-pad readers, `vodka-raw-mouse`, `bindings-watch`, `larp-haptics` | `modules/gameinput/*`, `mouselook.rs:560` | 1 each / per pad |
| GPU side: `larp-window`, `larp-relay`, `larp-land`, `larp-late-wait`, `larp-value-wait`, `larp-submit-ahead`, `larp-upload-heaps`, `larp-heap-release`, `larp-upload-arenas`, `larp-driver-cache`, `larp-reaper`, `larp-stall`, `larp-frame-pacer`, overlay/advisor | `larp-gpu/src/*` | mostly 1 each (see GRAPHICS.md) |
| `ultrawide-patcher`, `ultrawide-window` | `larp-ultrawide/src/lib.rs` | when enabled |

The layer's "frame threads" (translators with `LARP_THIN_CORES=fast`, queue/submit threads,
frame generation) are bound with the title through `larp_gpu::on_frame_thread`.
`effective_frame_threads()` (`placement.rs:885`, bound mask popcount, else
`available_parallelism`) feeds many pool sizes and small-CPU guards.

## 3. Memory

### 3.1 The console model

`larp-gpu/src/console.rs`: `title_memory()` returns (GPU-optimal, standard) = Series X
(10 GiB, 3.5 GiB), Series S (0, 7,776 MiB). The model also answers the device-type
registry query (`modules/xsystem.rs`), and the title picks its own budgets by device type.

### 3.2 `xmem.dll` (`crates/larp-hle/src/modules/xmem.rs`)

Module doc: the GPU side works from CPU addresses (unified memory), so memory types and
bandwidth classes change nothing; address constraints (alignment, 2 MiB pages, bit limits)
are honoured.

- `XMemVirtualAlloc` (218): host `VirtualAlloc2` with address requirements
  (`address_range`, 102): 32-bit flag -> below 4 GiB; otherwise 4 GiB up to 2^40 (or the
  narrower field the flags give). Console GPU-access, write-combine and uncached protection
  bits are dropped (`HOST_PROTECTION = 0x1ff`). 2 MiB-page requests get 2 MiB alignment, not
  large pages. 64 KiB-page reservations that do not commit become placeholders (to receive
  physical pages later). Every other runtime-placed reservation gets `MEM_WRITE_WATCH` so
  the GPU side can copy only written pages. The labels the title gave are kept in
  `larp_gpu::regions`. The write-combined heap is reserved and committed on demand
  (`larp_gpu::wcdemand`).
- `reserve_low4g_cushion()` (117): reserves 512/384/256 MiB below 4 GiB before device
  creation so driver mappings cannot fragment the space the title's 185 MiB 32-bit graphics
  heap needs; released and retried on a failed 32-bit allocation.
- `XMemAllocatePhysicalPages` (798): one pagefile-backed section per call (64 KiB pages),
  `SEC_COMMIT`, falling back to `SEC_RESERVE` with commit-on-map when the commit charge is
  refused (the title asks for 6.1 GiB at once). Page numbers are synthetic.
  `XMemMapPhysicalPages(Scatter)` maps views (`MapViewOfFile3`) into placeholders; adjacent
  views are joined up to 64 pages to keep the view count low (`VIEW_MOST`).
- The alias pool's section stays uncommitted (`alias_pool_pages`, 532): its resources live
  only on the card; a stray touch commits a page from a vectored handler and is counted.
- `XMemAlloc/XMemFree` (398) call the title's exported `__XMemAllocationHooks__` when
  present; `XMemAllocDefault` uses the Rust global allocator (mimalloc in non-diagnostics
  builds) with a header and a sharded registry, or `XMemVirtualAlloc` for 32-bit requests.
- `XMemGetWorkingSetStatistics` (1638): limit = console title memory minus transferred
  (13.5 GiB on Series X), used = the whole process's `PagefileUsage`. **Uncertain** whether
  the title budgets from it; the code comment says it is logged to find out.
- `XMemTransferMemory`: bookkeeping only, capped at the standard pool.

### 3.3 Unified memory on a split-memory PC

The title writes GPU resources into ordinary title memory. The GPU side keeps card copies
and finds what changed through write watching (4 KiB dirty bits folded to 64 KiB) and, for
physical-page views that cannot be watched, by leaving copied 64 KiB blocks read-only and
catching the first write in a vectored handler (`larp-gpu/src/watch.rs`). `files::ReadFile`
and `fread` are overridden so kernel writes into such guarded blocks do not fail
(`modules/files.rs:517-581`). Details in GRAPHICS.md.

### 3.4 The title's fixed pools and what is changed

From `larp_game::hooks::Capacities` (`crates/larp-game/src/hooks.rs:302`, values at 1641)
and `apps/larp/src/hooks.rs` `capacities()` (415). `larp-ultrawide` can take over these
three capacity sites when it patches the resolution.

| Pool | Console value (S / X) | Runtime |
|---|---|---|
| Write-combined heap (`g_mem_memtype_size_table`) | 0x4FD00000 (1277 MiB) / 0x89700000 (2199 MiB) | patched to `WC_HEAP = 0xF0000000` (3840 MiB, the u32 allocator's limit), reserved and committed as allocated |
| Alias pool (64 KiB pages) | 0x1290 (297 MiB) / 0x2C60 (710 MiB) | patched to `ALIAS_PAGES = 0x8000` (2 GiB); page table moved out of the image |
| Back-buffer block budget | 0x05200000 / 0x04000000 | recomputed from the output size (`backbuffer_budget_for`, 613) |
| Streaming pool and 10 category budgets (`xmem_set_stream_budgets`) | constants by console | pool kept; pager replaced by `larp-gpu/src/pager.rs`; categories only lowered: `--stream-budget`, or automatically to a third of min(card, process budget) on cards under 10 GiB (`auto_category_target`, 426); never raised |
| Per-recording-thread static arrays | sized for 5 threads (both) | moved and extended (section 2) |

### 3.5 Card memory (VRAM)

`larp-gpu/src/cardmem.rs`: one budget for the layer = min(DXGI process budget,
`--card-budget`), target = budget - max(budget/32, 160 MiB) (`Figures::target`, 125). Pools
are classed Cache (dropped first), Placeable (may live in system memory), TitleDemand
(streamed textures/geometry, left to the title's budgets plus a texture-detail drop and
streaming pressure), Required. The title's own budgets do not look at the host card.

### 3.6 Host RAM thresholds

- Pipelines (`larp-gpu/src/pipeline/make.rs`): 1.5 GiB free RAM per worker; throttle at
  1 GiB critical / 2 GiB commit-low / 3 GiB resume (3249-3251); preload floors 4 GiB unseen,
  2 GiB drawn, 1.5 GiB forced (120-122).
- `LARP_HOST_RAM_FLOOR_MB` (opt-in, default off) gates optional system-memory card mirrors
  (`larp-gpu/src/host.rs:802`).
- DirectStorage: worker cap by RAM (`dstorage.rs:556`), zlib working-set cache
  (`LARP_INFLATE_CACHE_MB`, max 2048), store write queue 256 MiB, on-disk store cap
  `LARP_DSTORAGE_CACHE_GB` (default 256).

## 4. Audio

Path: the title's own mixer (fmod's console build per `audio.rs:13`) -> host WASAPI through
`ISpatialAudioClient` (host COM, not intercepted). The runtime implements only the console
coprocessors the mixer feeds from.

- `acphal.dll` (`modules/audio.rs`): APU heap (host memory with 32-bit device addresses from
  `0x10000`), SHAPE context arrays, the coprocessor's command/message queues (each command
  acknowledged immediately; 375 audio frames/s of 128 samples at 48 kHz), and the XMA
  decoder. Enabled XMA contexts are decoded (`larp-formats/src/xma.rs`) by 2 threads
  (`XMA_WORKERS`, 1245) into the title's output rings, decoding up to `LARP_AUDIO_BUFFER_MS`
  ahead (default 60, max 500); `LARP_XMA_HOLD_MS` (50), `LARP_XMA_REFILL`,
  `LARP_AUDIO_PRIORITY` (time-critical + MMCSS for the decoders, default on). Other SHAPE
  units (SRC, EQ, filters, flowgraph mixing) are not emulated; the doc says voices needing
  them stay silent and the title uses only XMA contexts.
- `xapu.dll` (`modules/apu.rs`): Opus packets to float PCM. libopus 1.5.2 by default
  (`larp-opus`), `LARP_OPUS=pure` switches to `opus-pure`. Commands are spread over the APU
  worker pool by stream; results dequeued in submission order.
- `chad.dll` (`modules/dsp.rs`): partitioned FFT convolution of 1024-frame mono blocks (the
  reverb submixes), on the DSP worker pool. Stereo and 512-frame variants output zeros (the
  title activates none).
- Hooks: spatial-audio endpoint fallback (tries other endpoints, then stereo, when the
  default refuses `ISpatialAudioClient`), mixer lock release on zero output.
- `xaudio2_9.dll` and Media Foundation are host pass-through. **Uncertain** whether the title
  uses XAudio2 for anything.
- Threads: the title's mixer thread runs at `TIME_CRITICAL` (kept by the priority cap),
  bound like other title threads; audio workers follow the frame pool (`LARP_AUDIO_CORES`).
  Speech synthesis is silent.
- DualSense haptics: the title's `PadHaptics` submix is routed to the controller's actuators
  (`modules/gameinput/haptics.rs`).

## 5. Storage and saves

### 5.1 Paths

`larp-core/src/config.rs`: `LARP_GAME_DIR`, `LARP_CACHE_DIR`, `LARP_DATA_DIR`; defaults are
`data/` and `cache/` beside `moonshine-runtime.exe` when those folders exist (portable), else
`%LOCALAPPDATA%\larp\{data,cache}`. Every write location is checked to be outside the
source tree (`policy.rs`). With title id `7952987A`, saves are e.g. under
`%LOCALAPPDATA%\larp\data\7952987A\saves\`.

| What | Where |
|---|---|
| Prepared images | `<cache>/images/larp-image-<16 hex>.dll` |
| Shader / pipeline caches | `<cache>/shaders`, `<cache>/pipelines` |
| DirectStorage decoded store | `<cache>/dstorage/{data.bin,index.bin}` |
| Persistent local storage | `<data>/<TITLEID>/storage` (quota from the manifest) |
| Game saves | `<data>/<TITLEID>/saves/<XUID 16 hex>/<config>/<container>/v<N>/` |
| Layer settings | `<data>/<TITLEID>/settings.ini` |
| Temp (`T:`) | `<data>/<TITLEID>/temp` |
| Crash log | `<data>/<TITLEID>/crashes.log` |

### 5.2 File system mapping (`modules/files.rs`)

Every path-taking import is bound here. Paths on a mounted virtual drive (`X:\`, `X:/`,
`\\?\X:\`) are rewritten to the host folder and passed to the host's wide function; others
pass unchanged. Fixed letters: `G:` = game folder, `T:` = temp (`mount_at`, 69). Persistent
storage gets a free letter from `Z` downward (`mount`, 50). Media Foundation's source
resolver is proxied so only local files open and virtual-drive paths are rewritten
(`modules/media.rs`).

### 5.3 DirectStorage (`modules/dstorage.rs`)

The console's `XCRDAPI.dll`, implemented entirely on the CPU; Windows DirectStorage is not
used. The factory opens files and creates queues and status arrays. All queues feed one
worker pool: requests start in queue order, queues are served by weighted round robin over
priorities (about 10x per level), completion is published in order per
queue. Each request reads (file via positioned reads, or memory), inflates zlib (libdeflate
1.27 via `larp-deflate`, `LARP_INFLATE=zlib` for `zlib-rs`), unpacks BCPack
(`larp-formats/src/bcpack.rs`, `fast-bcpack`) and writes the destination address.
Destinations that are physical pages fail. BCPack results from files are kept in a
persistent store keyed by file path/size/mtime, offset, sizes and decode options
(`dstorage/store.rs`). Streamed texture destinations may go straight to the layer's mip
store (`larp_gpu::mips::Destination`).

### 5.4 Game saves (`modules/xgamesave.rs`)

XGameSave providers are folders per user (fixed offline XUID) and service configuration;
containers are folders. Updates are atomic: a full new version is written to `v<N>.new/`
(unchanged blobs hard-linked), then renamed to `v<N>`; the highest committed version wins.
Exact names are kept in a `manifest`. No cloud sync. Pending saves are drained on exit
(`lifecycle::drain_saves`, `kernel::exit`). The launcher has a save import tool (`launcher/src-tauri/src/save_import*`) that shares the layout code
(`xgamesave/layout.rs`).

## 6. Input (overview)

`gameinput.dll` (`modules/gameinput.rs`) gives the title exactly one gamepad and one
keyboard, connected for the whole run. Host pads come from SDL3 (`sdl.rs`, `SDL3.dll`
loaded at run time) or XInput, and PlayStation pads also directly from HID
(`playstation.rs`: DS4, DualSense, DualSense Edge; adaptive triggers, light bar, touchpad).
All are merged into the single pad each poll. Mouse and keyboard become pad input from
`bindings.ini` (`mnk.rs`, path in `LARP_MNK_BINDINGS`, hot-reloaded). Mouse aiming bypasses
the stick: `mouselook.rs` hooks the title's `look_pull` and adds raw `WM_INPUT` deltas to the
camera (own raw-input thread). `menumouse.rs` drives menus and the map with the cursor.
`native_actions.rs` and `vehicle.rs` hook the title's control system for PC-only actions and
vehicle camera. Prompts can show key caps or PlayStation glyphs via a title hook.
Details are in the separate input document.

## 7. Settings and configuration

### 7.1 `settings.ini`

- Definitions: `crates/larp-game/src/settings.rs` `SETTINGS` (line 429): key, page
  (`[picture]` or `[untested]`), target (a field offset in the title's 0x6F8-byte settings
  block, or a layer option), choices, when it takes effect (`Start`, `Reset`, `Now`) and an
  optional env var.
- Runtime: `crates/larp-hle/src/settings.rs`; file I/O preserves comments
  (`settings/file.rs`); the F10 overlay menu edits values (`settings/menu.rs`).
  `settings::load` (491) runs before hooks; the `settings` hook writes values into the
  title's settings block at `frame_settings_mgr_apply` and queues live changes through the
  title's settings manager update.
- An option's env var, when set, overrides the file (`Opt::written`; `env()`, ~217). For
  title fields the env value is any integer 1..1000, so e.g. `LARP_FRAME_RATE=144` is
  accepted even though the file/menu offers 20-120.
- Keys include `resolution` (`LARP_RESOLUTION`, start-only, title's fixed size list unless
  ultrawide patches), `display_mode`, `hdr*`, `frame_rate`, `upscaler*`,
  `ray_reconstruction`, `frame_generation`, `reflex`, `texture_detail`, `first_person*`,
  screen effects, `draw_scale`, `crowd_density`, `traffic_density`, `taa`, `motion_blur*`,
  `gamma`, `sync_interval`, `rain_fix`, `panel_scale`, `perf_alerts`.
- The launcher reads/writes the same file with the same table (it `#[path]`-includes
  `larp-game/src/settings.rs`; `launcher/src-tauri/src/settings.rs:150`).

### 7.2 `bindings.ini`

Key bindings for mouse/keyboard as pad (`modules/gameinput/mnk.rs`), plus `Prompts`
(auto/keys/playstation/xbox) and options such as `NativeActions`, `VehicleAutoCenter`.
Located by `LARP_MNK_BINDINGS`; the launcher defaults it to `<game dir>\bindings.ini`, or
`<data dir>\bindings.ini` when that exists and the game-dir one does not
(`launcher/src-tauri/src/bindings.rs:199`).

### 7.3 Environment variables

About 450 distinct `LARP_*` names are read across the code. Groups: paths (`LARP_GAME_DIR`,
`LARP_CACHE_DIR`, `LARP_DATA_DIR`, `LARP_SHADER_REPLACE`, runtime DLL paths), settings
overrides (section 7.1), placement and priority (`LARP_CORES`, `LARP_AUDIO_CORES`,
`LARP_BG_ECORES`, `LARP_TITLE_PRIORITY_MAX`, `LARP_DENORMALS`, `LARP_SUBRENDER_WORKERS`),
pool sizes (`LARP_PIPELINE_WORKERS`, `LARP_THIN_THREADS`, `LARP_DSTORAGE_WORKERS`), audio
(`LARP_AUDIO_*`, `LARP_XMA_*`, `LARP_OPUS`), storage (`LARP_INFLATE*`, `LARP_DSTORAGE_*`),
frame rate guard (`LARP_HIGH_RATE_GUARD`), feature toggles, and diagnostics. `larp-core/src/switch.rs`
defines the on/off word parsing. `larp-gpu/src/pipeline/manifest.rs` hashes a subset into
the pipeline cache key. Other files: `ultrawide\uw-options.ini` (VI-Ultrawide), `mods\`.

### 7.4 Launcher to runtime

- `launcher-config.json` (`launcher/src-tauri/src/config.rs`: `Paths`, `LaunchOptions`,
  `Theme`) lives in the launcher base directory: beside the launcher if it holds a
  `launcher-config.json` or `moonshine-portable.txt`; a legacy `F:/UserData/larp-launcher` if it
  has a config there; otherwise Tauri's `app_config_dir` for `com.memez.moonshine`
  (`platform/windows/paths.rs`, `base_dir`; on Windows normally `%APPDATA%\com.memez.moonshine`).
  A new configuration puts `data` and `cache` in that same folder.
- Launch (`process/environment.rs` `build`, 149; `platform/windows/launch.rs`): spawns
  `moonshine-runtime.exe` with `CREATE_NO_WINDOW`, stdout/stderr piped. It first
  removes every launcher-managed `LARP_*` variable (`MANAGED_LARP_ENV_KEYS`, 64) from the
  child environment, then sets them from the config (`LARP_LOG=info`, paths,
  `LARP_MNK_BINDINGS`, `LARP_RESOLUTION`, `LARP_SUBRENDER_WORKERS`, DualSense, mods, upscaler
  runtimes, etc.). Unmanaged `LARP_*` variables set by the user pass through.
- Command line: `moonshine-runtime.exe run <game>\game_scarlett_master.exe --execute --console <model>
  [--stream-budget MB] [--card-budget MB] -- [-skipToIIS]`.
- Graphics options are written to `settings.ini` by the launcher; the shader preparation
  flow runs `moonshine-runtime.exe prepare-shaders <game dir>` (or `translate`).

## 8. Graphics

`d3d12_xs.dll` is replaced by `larp-gpu`: `D3D12XboxCreateDevice` (`modules/d3d12x.rs`)
creates a console-shaped device on desktop D3D12 (Agility SDK exported from `moonshine-runtime.exe`,
`apps/larp/src/agility.rs`), console shaders are translated to DXIL by `larp-shader` and
cached, many title graphics functions are detoured to feed the layer (section 1.11), and
frame pacing, card memory budgeting and upscaler/frame-generation substitution live there.
See `docs/dev/GRAPHICS.md`.

## 9. Non-native pieces (each place runtime code sits between the title and Windows)

### 9.1 Loader layer (every run)

- The title is not a process image: it is a patched DLL copy loaded into `moonshine-runtime.exe`, with
  imports bound by our resolver instead of the Windows loader (`larp-loader`).
- `gs:[0x58]` TLS loads rewritten into calls to thunks (53,246 sites).
- Thread attach/detach notices forwarded by our TLS callback; process detach driven by our
  `atexit` handler; emulated loader lock for late `LoadLibrary`.
- Zen 2-only instructions: static `clzero` loop rewrite on hosts without `CLZERO`, plus a
  vectored handler that emulates the rest per fault.
- Unimplemented-import stubs; crash handlers; code pages near the image (relays,
  trampolines, moved tables).

### 9.2 Intercepted Windows APIs (title calls a runtime function first)

- `kernel`: module handles/paths, `LoadLibrary`/`GetProcAddress`/`FreeLibrary`, CRT
  `exit/abort/terminate`, argv, debug output, unhandled filter, locale.
- `files`: every path-taking file API and CRT stdio function; `ReadFile`/`fread`.
- `placement`: `CreateThread`, affinity and priority calls. `waits`: `Sleep`.
- `lifecycle`: `CreateWindowEx*` (window fitted to the work area), app-state notifications.
- `net` (loopback only), `media` (source resolver proxy), `xsystem` (device-type registry).

### 9.3 Console-only libraries implemented by the runtime

`xmem`, `xgameruntime` (all areas), `gameinput`, `d3d12_xs`, `xg_xs`, `acphal`, `xapu`,
`chad`, `xcrdapi` (see 1.5). FidelityFX loader and `XboxBvhBuilder` imports are re-pointed
to the layer after binding.

### 9.4 Host pass-through (already native)

Everything in the `HostPolicy` list (1.5) not overridden by name: synchronization (except
`Sleep`), heap/CRT, threadpool, sysinfo, COM, WASAPI/spatial audio, XAudio2, crypto,
window/message APIs other than `CreateWindowEx`.

### 9.5 Patches and detours in title code (1.0.2.1 only)

Listed in 1.11. Those that change behaviour rather than feed the graphics translation:
recording-thread expansion and phase scheduler, fence wait -> `WaitOnAddress`, range
allocator lock, capacities, stream pager and category scaling, stream band choice, turn-limit
NOP, game clock for >60 caps, settings injection, input hooks, population scaling, audio
fallback and mix unlock, weather/rain fixes, watchdog feeding, denoiser and ultrawide
patches, user mods.

### 9.6 Runtime work on the side of the title

XMA/Opus/convolution decoding, DirectStorage read/inflate/BCPack with a disk cache, GPU
translation with title-memory write tracking and card copies, input polling merging host
devices into one pad: all on runtime threads.

### 9.7 Console assumptions still fixed

- 14 console processors in the title's affinity masks (dropped by default, translated only in
  `LARP_CORES=title`).
- 5 recording threads compiled in; raised to at most 8 (byte-wide slot mask).
- Frame pacing emulates the console's 60 Hz frame events. Caps offered are
  20/30/40/60/90/120; above 60 the layer paces the cap itself and holds it at 60 after 3 s
  of game time running >1.1x wall time (`larp-gpu/src/frame.rs:94-99`, engine clock from
  `larp-hle/src/gameclock.rs`; `LARP_HIGH_RATE_GUARD=0` disables). Without an engine clock
  (other builds) caps above 60 are held at 60.
- Title memory figures reported to the title: Series X 10 + 3.5 GiB, Series S 7,776 MiB.
- Write-combined heap, alias pool and back-buffer budget sized by console (patched, see 3.4);
  the WC heap stays bounded by the title's u32 offsets (3840 MiB), the alias pool by its
  32-bit byte conversion (2 GiB).
- Streaming pool and category budgets are console constants; the runtime can only lower
  categories, never raise them.
- Resolution: the title's own fixed list of output sizes, applied at start only; unlisted
  sizes need the ultrawide patches.
- Address ranges: title memory kept below 2^40, 32-bit graphics heap below 4 GiB.
- Single user, offline, one pad plus keyboard; no network beyond loopback.
- MXCSR FTZ/DAZ forced on title threads to match the console.
- XMA decoder thread count fixed at 2.
