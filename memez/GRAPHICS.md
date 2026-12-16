# Graphics path: what runs every frame, and how native it can get

Internal notes for branch `memez/native-120`. Paths are relative to the repo root; line numbers are
as of this branch and will drift. Figures quoted from code comments, README or CHANGELOG are
measurements made by whoever wrote them, on their hardware; none were re-measured for these notes.
Anything marked "uncertain" was not confirmed from the code.

Short version:

- The title never hands over a raw console command buffer. Every GPU command arrives as a call on a
  D3D12.X vtable that the layer implements, because the layer keeps the inline-packet limits at zero.
  No PM4 parsing exists in the tree.
- Those calls still describe console state: descriptors are 32-byte records in title memory, tables are
  addresses, GPU addresses are CPU addresses, shaders are GFX10 machine code. Every draw is therefore
  re-expressed for the PC on the CPU, every frame, and every submission pays for keeping two copies of
  memory coherent (title memory and host copies).
- Shaders are translated once and cached on disk; pipelines are cached as driver blobs. That part is
  already close to "convert once". The per-draw and per-submission work is not, and most of it cannot
  be removed without changing what the title's renderer emits.

---

## 1. What the title hands the runtime each frame

### 1.1 Calls, not packets

D3D12.X lets the title inline command recording: the title's code writes packets straight into the
list's memory while the list's put pointer is below a limit, and calls the list method otherwise.

- `crates/larp-gpu/src/lib.rs` (module doc) states the layer's choice: lists keep the limits at zero,
  "so every command arrives here as a call, to be run on host D3D12".
- `crates/larp-gpu/src/list.rs:99` `struct List`; `put: [u64; 5]` at line 104 is never raised.
- `crates/larp-gpu/src/device.rs:103-119` `struct Device`; `out_of_line[0] = 1` ("calls the title would
  otherwise inline come to the table").
- Pipeline objects have an 8-dword packet area the title copies inline (`pipeline.rs:15`, field at
  `pipeline.rs:911`); the layer leaves it zero (`pipeline.rs:1142`).
- A search for PM4 / type-3 packet handling in `larp-gpu`, `larp-hle`, `larp-loader` finds nothing.
  The runtime does not parse command buffers and would not need to unless the limits were raised.

Entry point: `crates/larp-hle/src/modules/d3d12x.rs` exports `D3D12XboxCreateDevice`,
`D3D12ConfigureVirtualMemoryX`, `D3D12SerializeRootSignature(+Versioned)`,
`D3D12CreateRootSignatureDeserializer`; `use_shader_cache` (line 41) points the shader and pipeline
caches at `LARP_CACHE_DIR/shaders` (called from `apps/larp/src/run.rs:48`).

### 1.2 Interfaces implemented

| Object | Table | Notes |
|---|---|---|
| Device | `device.rs:365` `FUNCTIONS` (160 slots) | create queue/allocator/list (0x40-0x60, list_x 0x248), graphics/compute pipelines (0x50/0x58, compute_x 0x1f0, stream 0x2b0), descriptor heaps and views (0x70-0xc0, placed SRV/UAV 0x230/0x238, sampler_x 0x1e8), committed/placed/heap (0xd8-0xe8, CommittedX 0x260, 0x3f8, at-address 0x428), fences, queries, command signatures, frame interval/schedule/wait/statistics (0x270-0x288). |
| Device, pipeline library | `device.rs:348` `unknown_pipeline<0x1c8/0x218>` | The title's precompiled-pipeline-library fast path. Returns `E_NOTIMPL`; the title then falls back to the normal create methods for each pipeline. |
| Command list | `list.rs:3044` `METHODS`, `:3099` `MORE_METHODS`, `:3134` `NEWER_METHODS`, `:3140` `list_table` | Draw (12), DrawIndexed (13), Dispatch (14), copies (15-17, 60, 83, 84), resolve, IA/RS/OM state (20-24), SetPipelineState (25), ResourceBarrier (26), heaps (32), root tables/constants/views (35-46), IB/VB (47/48), targets (50), clears (51/52), ExecuteIndirect (59), depth bounds (68), memory writes (69/70), memory-value waits (71/72), DispatchMesh (127), queries (28-30), dispatch_x (78), dispatch_mesh_x (98), pipeline syncs (129/130), reset_x (137), quad mask (142), barrier groups (146), allocate_upload (148). Root signature setters (33/34) and shading-rate are `ignored_state`. |
| Command queue | `queue.rs:1272` `METHODS`, `:1305` `queue_table` | ExecuteCommandLists (`execute`, 793), execute_x (880), Signal (896), Wait (933), timestamp frequency (fixed 100 MHz), PresentX (`present`, 1105). Newer queues' slots are shifted by two (`newer_slot`). |
| Descriptors | `descriptor.rs` | Views are 32-byte records written into title memory at the handle's address; `copy_simple` (1928) and `copy` (1960) copy records and `mirror` each slot to the host heap. |
| Root signatures | `root.rs` | Serialized through the host; console flags (bit 24 up) dropped. Not used to bind: each host pipeline brings its own root signature (`pipeline/host.rs`). |
| XG, DirectStorage, BVH builder | `larp-hle/src/modules/xg.rs`, `dstorage.rs`, `larp-gpu/src/bvh.rs` | XG answers swizzle modes; DirectStorage decodes BCPack/zlib on CPU; `XboxBvhBuilder.dll` calls are hooked into host DXR builds. |

### 1.3 Recording: thin lists and translator threads

`crates/larp-gpu/src/list/thin.rs` (header lines 1-45). On by default (`on()` around line 70;
`LARP_DEFER_LISTS=0` turns it off, `auto` chooses at run time).

- A title list call only appends its arguments (and copies of anything D3D12 reads at call time:
  arrays, structures, RTV/DSV/clear views) to a word stream. Every `CHUNK` = 384 words the stream is
  handed to translator threads.
- Translator threads `larp-list-{i}` (spawned in `start`, `thin.rs:1666`, thread count from
  `threads_for`, `thin.rs:1637`: `LARP_THIN_THREADS` up to 32, else 2 on <=6 logical or 1-4 physical
  cores, 3 on <=8, otherwise min(logical/2, 8)) replay the stream call by call through the original
  list methods onto a host list the title never sees (`translate`, `thin.rs:2685`).
- At submission, `queue::execute` calls `thin_submitted` (`list.rs:3191` -> `thin.rs:1851`); the
  submitting thread waits for its lists to be translated and translates any list no worker has started.
- Methods not written down go through `with_state` / `recording_host`, which first wait for the stream
  so far to be translated.
- Why it exists (thin.rs header, an xperf at a heavy spot): six recording threads ~55% busy each, 72%
  of their time in larp and the driver, 28% in the title's own code. The translation is the same work,
  moved off the title's threads.

So the "translation" is a replay of the title's call stream on our threads, not a decode of a command
buffer. It still runs once per recorded list, every frame.

### 1.4 What one draw costs on the CPU

A translated draw goes through `crates/larp-gpu/src/draw.rs`:

- `draw` (10511), `draw_indexed` (10692), `execute_indirect` (10785), `dispatch` (6738),
  `dispatch_mesh` (7615). Each calls `prepare_for` (5244) / `prepare_with` (5258) and then
  `State::bind` (5448).
- `State::bind` (tracy zone "draw: bind (pipeline, roots, tables)"):
  - looks up the host pipeline for the title pipeline (`pipeline.rs:959` `host_pipeline` ->
    `pipeline/make.rs:958` `ready`), possibly waiting for it (section 2.5);
  - `SetDescriptorHeaps`, `Set{Graphics,Compute}RootSignature` (the host pipeline's own),
    `SetPipelineState` when changed;
  - user-data root constants, compared with what was sent last and skipped when equal (`Sent`, around
    line 3970);
  - root CBV/SRV/UAV: each title address is looked up in the shadow map (which host buffer holds that
    title range), the range is marked to refresh, and a constant buffer not 256-byte aligned on the
    host is copied to scratch upload memory (`root_view`, 3823);
  - descriptor tables: the title binds a table by address in its own memory. Each table is converted
    into a list of host view slots written to per-list scratch memory, which translated shaders read
    through `t<SLOT_TABLES>` (`table_lists` ~8954, `stage_lists` ~9006). Per-stage caches
    (`table_lists`, `sampler_tables`, `memory_ready`, `promoted`) cut repeated work within a list.
- `input_buffers` (5298): vertex and index buffers are title addresses; the host binds host copies.
- `targets_used` (5383): render targets and depth bound from the host textures that stand for the
  title's views.
- Draw-shape fixes: rect lists expanded (the console has rect primitives; `draw` does the expansion),
  quad-mask draws switched to a quad-mask pipeline variant, draws whose pipeline is not ready are
  dropped and counted (`DROPPED`).
- `execute_indirect`: arguments are copied and clamped on the GPU by a layer compute shader before the
  host `ExecuteIndirect` (`indirect.rs`).
- UAV ranges: a buffer range bound through a UAV in a shader that can store to buffers is snapshotted
  before the submission and compared after it (draw.rs:104-109 records the cost before that filter
  was added: "3.97 GB a frame in 31 submissions").

### 1.5 Barriers

`crates/larp-gpu/src/barriers.rs`. The title uses enhanced barriers (`barrier_groups`, list slot 146;
`barrier`, `list.rs:1115`). These pass to the host nearly one to one. Rewrites: buffer barriers become
global barriers (title buffers live in host copies that do not map one to one onto title buffers);
texture layout fixes (shader-resource -> generic-read, console layout 31 -> common, depth+UAV textures
go to common with twin copies). Pipeline syncs (`sync_cache` / `sync_wait`, `list.rs:2192-2213`):
the cache action records nothing; the wait becomes a global ALL/COMMON barrier.

### 1.6 Submission: `queue::execute` -> `Host::submit`

`queue.rs:793` `execute`: thin lists are collected, cut at memory-value waits (`list.rs:511` `cut`,
`604` `end_at_write`), detached or held (`detach`, `list.rs:804`), then `Host::execute`
(`host.rs:10807`). `release_held` runs at present (queue.rs `present`), so nothing waits across frames.

The title has one graphics and four compute queues; the host has a graphics queue, one compute queue
for all four, and a copy queue (`queues.rs` header). Cross-queue ordering uses host fence waits placed
only where something asks (title value waits, shared textures, layer copies).

`host.rs:11440` `Host::submit` runs under one submission lock ("one submission at a time from
preparation to copy-back", line ~11463). Stages, as named for tracy in `submitzones.rs:21-62`:

| Stage | What it does |
|---|---|
| Lock | wait for the submission lock |
| Plan | `plan_card_order`: which host queue fences to wait on |
| Blocked / Sweep | settle flights if required; about every 1.5 s a sweep that releases idle host objects (needs nothing in flight) |
| Begin | `make_waiting`, `shadow::preparing` |
| AskOnce (11628) | one `GetWriteWatch(RESET)` over watched title memory (`watch.rs:768`), plus VEH guard checks for physical-page views (`safecopy.rs:219`, `shadow.rs:3564`) |
| Steps | `run_deferred` of each list: the fills deferred during translation (copies of title bytes into host copies / scratch) |
| Preludes | per-list prelude (fills done on the card) |
| Flush | `Batch::flush` of the copies |
| Snapshots | snapshots of ranges shaders will write, for the compare afterwards |
| PiecesSend / TextureSend / SmallSend / CardBefore | streamed buffer pieces, texture uploads, small sends, copies into card-resident host copies |
| Execute | host `ExecuteCommandLists`, `Signal`, card-clock signal |
| After / Sync | declared written ranges; in sync mode the wait for the GPU |

Late mode (`host.rs:5260` `late()`, on unless `LARP_GPU_TIMING` is set; long doc at 5162-5258):
submissions are sent ahead as "flights". The thread `larp-relay` (`relay_worker`, `host.rs:7415`)
lands them: compares snapshots, merges and copies GPU-written bytes back into title memory, signals
the title's fences. `larp-land` (`lander`, 7303) resets and recycles landed lists;
`larp-late-wait` (`late_helper`) releases held queue work. A title thread that needs a result (a fence
value, bytes the GPU wrote) waits at a settle (`settle`, 11426; `relay_wait`, 7366).

### 1.7 Threads

| Thread | Owner | Per-frame role |
|---|---|---|
| Title render workers (5 in the build, 6-8 with `apps/larp/src/subrender.rs`) | title | call list methods; with thin lists they mostly append words |
| Title submit thread | title | ExecuteCommandLists, PresentX, frame waits; also drains its own lists' translation and runs `Host::submit` (copies, snapshots, write-watch) |
| `larp-list-{i}` | layer | list translation (section 1.3/1.4) |
| `larp-relay`, `larp-land`, `larp-late-wait` | layer | landing flights, copy-back, list recycling |
| `larp-pipelines-{i}`, `larp-pipeline-blobs-{i}`, `larp-pipelines-listed` | layer | host pipeline creation, blob loading |
| `larp-textures-{i}` (`texevents.rs:1353`, `LARP_TEXEVENT_THREADS`), `larp-upload-arenas` | layer | texture reads and detiling into upload memory |
| DirectStorage workers (`larp-hle` `dstorage.rs`) | layer | BCPack / zlib decode |
| `larp-wide-{i}` (`shadow.rs:1437`) | layer | kept pool that runs shadow-copy jobs split across threads, for the submitting side and the relay |
| `larp-frame-pacer` | layer | FSR frame generation pacing only |
| `larp-perf-overlay`, `larp-perf-advisor`, `larp-caption` | layer | instrumentation |
| `larp-submit-ahead` | layer | opt-in (`LARP_SUBMIT_AHEAD=1`, `submitahead.rs`) |

---

## 2. Shaders and pipelines

### 2.1 Console shader format

A title shader is a DXBC container whose DXIL part carries `XDAT`/`XBCH` blobs: zlib-packed GFX10
(RDNA2) machine code plus metadata (`crates/larp-shader/src/native.rs`). The DXIL in the container is
not what the console runs and is not used as the source.

### 2.2 Translation to DXIL: no DXC at run time

`crates/larp-shader` decodes the GFX10 ISA and emits DXIL bitcode itself (`emit/bitcode.rs`, LLVM 3.7
bitcode writer; `emit/mod.rs` binding scheme). Entry: `translate` (`emit/mod.rs:617`), with a second
try in wave32 form on AMD wave64 hosts. The crate depends on `zlib-rs` and `blake3`; no DXC.
Translated containers carry their own hash; `emit/validator.rs` uses `dxil.dll` only for offline batch
validation.

Binding scheme the translator imposes on every shader (`emit/mod.rs` header): console user data as
root constants at `b0 space0`; views through SM 6.6 `ResourceDescriptorHeap` indexed by per-draw slot
lists at `t<SLOT_TABLES>`; static samplers; root CBV/SRV in `ROOT_CBV_SPACE`; vertex fetch from a raw
root SRV; mesh shaders as `ms_6_6`; rect lists through a GS. This scheme is the reason section 1.4's
table conversion exists: shaders read console-layout tables through layer-built lists.

DXC is used at build time only: `apps/larp/build.rs` compiles `shaders/replace/*.hlsl` (cs/ps/vs/ms_6_6,
`-HV 2021 -O3 -Qstrip_reflect`). The layer's own helper shaders (indirect clamp, detile, present
composition) are compiled at run time by FXC (`host.rs:3123` `compile`).

### 2.3 Shader replacement

`crates/larp-gpu/src/shader_replace.rs`, `shaders/replace/README.md`. `<hash>.<stage>.hlsl` (109 HLSL
files; 180 compute, 8 pixel, 5 vertex, 2 mesh entries including side files) compiled to
`<hash>.<stage>.dxil`. Translation still runs; only the DXIL is swapped, and the replacement must keep
the translation's binding interface (root constants, slot lists). A program the translator refuses
needs an `.interface` file. Replacement is per program, so it does not remove any per-draw binding work.

### 2.4 Shader cache

`crates/larp-gpu/src/shader_cache.rs`.

- Location: `LARP_CACHE_DIR/shaders` (`crates/larp-core/src/config.rs:28`), files at
  `<2 hex>/<rest>` (`crates/larp-pipeline/src/cache.rs:52` `path_for`), atomic writes, format magic
  `VSH5` (671).
- Key (`build`, 293; `cache_key`, 587; `translation_key`, 396): BLAKE3 over translator sources and
  `shader_cache.rs`, loop limit, the host's view-heap limits, wave32 / max wave size, float bits, AMD
  settings, NVIDIA flag, the values of `LARP_*` switches the translator reads (`larp-shader` `SWITCHES`),
  shader-opt mask, `rules_by_hash` digest, PostFX strips, and the container bytes.
- Variants per program (~380): `shader.dxil`, `shader-quad-mask.dxil`, `shader-replace-base.dxil`,
  `shader-quad-mask-lean.dxil`.
- Consequence: the cache is per translator build and per GPU vendor/limits. A new layer build
  invalidates every entry.

### 2.5 Pipelines

- Volume (`pipeline.rs` header, `pipeline/make.rs` header): ~60,000 pipelines created by the title in
  its first 20 s (54,474 VS/PS, 2,682 compute, 2,829 mesh), ~23,500 more after start (21,984 mesh);
  84,000-95,000 total. Keeping them all resident was measured at 11.7 GB.
- Creation is lazy and asynchronous: title create calls return at once; worker threads
  `larp-pipelines-{i}` make host pipelines. Each host pipeline has its own root signature
  (`pipeline/host.rs`). Driver calls run under SEH (`pipeline/compiler_guard.rs`).
- Disk blobs: per-pipeline `GetCachedBlob` output (`pipeline/blobs.rs`, files at `blobs/<2 hex>/<rest>`;
  replaced an earlier 5.35 GB pipeline library; `ByteGate` caps in-flight bytes at 256 MiB).
- Created-list replay (`pipeline/created.rs`) and warm manifest (`pipeline/manifest.rs`,
  `LARP_WARM_MANIFEST`) re-make known pipelines early in a run.
- Graphics pipelines made early are released and re-created from their blob at first draw, on the
  requesting thread (`claim` ~1459, `make_here` ~1504 in `pipeline/make.rs`); compute pipelines are
  kept. Make.rs comment: graphics pipelines took the driver at most 2.1 s (90% under 0.45 s), compute
  up to 14 s (90% under 2.6 s).
- At draw time `ready` (make.rs:958) waits up to `WAIT_BUDGET` = 500 ms (940) per frame for a pending
  pipeline; past that the draw is dropped (counted in the frame line). Options: `LARP_WAIT_PIPELINES=1`
  (`wait_all_graphics`), `LARP_QUAD_VARIANT_WAIT`, `LARP_LAZY_PIPELINES`, `LARP_SKIP_PIPELINES`,
  `LARP_SHED_DXIL`.

### 2.6 `vodka prepare-shaders`

`apps/larp/src/main.rs:181` (`PrepareShaders`), `apps/larp/src/translate/prepare.rs:433`
`prepare_shaders`. All modes translate shaders into the same cache with the same key as `run` (host
limits queried from the real device). Modes (prepare.rs:17-52): Fast translates only; Balanced also
makes host pipelines for compute shaders and for shaders of graphics pipelines drawn in earlier runs;
Full makes one for every translated shader. The pipeline check (`check_pipeline`,
`apps/larp/src/translate.rs:201`) pairs a vertex or mesh shader with a stub pixel shader and a pixel
shader with a stub vertex shader: not the title's real pipeline descriptions. `with_offline_shader`
(`pipeline/compiler_guard.rs:16`) keeps "never a driver blob or live pipeline key". So the step fills
the shader cache and, at most, the driver's own on-disk shader cache; it writes none of the
per-pipeline blobs the run loads (how much the driver-side cache shortens the real creation is
uncertain and not measured here).

### 2.7 What can still compile during play

1. A program not in the shader cache (new build of the layer, changed `LARP_*` switch, a program never
   seen before): translated on first bind.
2. A pipeline not in the created list or blob store: made by a worker or, for graphics, on the drawing
   thread; up to 500 ms of wait per frame, then dropped draws.
3. Graphics pipelines released after warm-up and re-created from blob at first draw: a blob load is a
   driver call on the title's thread.
4. Quad-mask and other variants made on first need.
5. Driver blob invalidation after a driver update: every blob is rejected and pipelines are compiled again.
6. Not shader compiles but similar stalls: texture event uploads and detiling, BCPack decode misses,
   RT "rehydrate" done as a full DXR build (`rt.rs`/`bvh.rs`), and flight settles.

---

## 3. Resources and memory

### 3.1 The memory model

Console memory is unified: the title's GPU addresses are CPU addresses (`lib.rs` doc,
`larp-hle/src/modules/xmem.rs` header). Title graphics memory is ordinary host memory allocated with
`MEM_WRITE_WATCH` (`xmem.rs:90`, `:267`). The host GPU cannot read it in place, so:

- Buffers: "shadow" host copies (`shadow.rs`, `memory.rs`, `regions.rs`). Before each submission
  the ranges the title CPU wrote are found (`watch.rs`: `GetWriteWatch` with reset, 4 KiB dirty bits
  over 64 KiB pages; `LARP_DIRTY_4K`) and copied up. Physical-page views use VEH read-only guards
  (`safecopy.rs`). Ranges GPU shaders write are snapshotted, compared after the submission and copied
  back to title memory (`copyback.rs`, relay thread).
- Descriptors: 32-byte view / 16-byte sampler records in title memory; host views made once per record
  content (`descriptor/stage.rs`, `descriptor/host.rs`). The title's `descriptor_table_fill` is
  detoured (`tablefill.rs`) so fills are known without rescanning.
- The title's graphics heap is fed as one card buffer by hooks (`heapfeed.rs`).

### 3.2 Textures

- Placed views at texture events (device 0x230): a host texture is described, its bytes are read
  from title memory and detiled into upload memory (`texevents.rs` header; `texture.rs:553`
  `detile_into`; layouts from `crates/larp-formats/src/texture.rs`, GFX10 addrlib algorithm), on
  `larp-textures-{i}` or inline by the drain.
- GPU detile (`detile_gpu.rs:273-280`, `LARP_GPU_DETILE`, default on) for addressable, non-XOR
  streamed BC mips.
- Swizzle modes: the title asks XG (`larp-hle/src/modules/xg.rs` `XGSuggestSwizzleMode`); defaults in
  `resource.rs` ~163-193.
- BCPack: decoded on CPU in DirectStorage workers (`larp-hle/src/modules/dstorage.rs`, `fast-bcpack`,
  `larp-formats/src/bcpack.rs`) with a persistent decoded-result store (`dstorage/store.rs`,
  `LARP_DSTORAGE_CACHE_GB`, default 256).
- DCC: the DCC options in `CreateCommittedResourceX` are ignored (`device.rs:408-410`); host
  compression is whatever the PC driver chooses.
- Textures the CPU reads are given readback copies (`copyback.rs`).

### 3.3 Memory replacements and residency

`pager.rs` replaces the title's streaming pager (`RegisterPagePoolX` / `CopyPageMappingsBatchX` are
never reached); `mips.rs` gives handles for streamed mips; `poolheap.rs` is an alias pool that
honours the title's page sharing (1,739 MiB of addresses over 360 MiB of pages on Series S; packed to
387 MiB); `pieces.rs` streamed buffer pieces; `sparse.rs` reserved buffers with `UpdateTileMappings`;
`wcheap.rs`, `staging.rs`, `hostmem.rs` pools; `cardmem/placeline.rs` placement;
`residency.rs` asynchronous `EnqueueMakeResident` for committed read-only textures (descriptor writers
`settle` on it, `descriptor/host.rs:4602`).

### 3.4 Per-frame copies

Every submission: write-watch query, copy of dirty title ranges into host copies (buffers, constants,
vertex/index data, upload blocks), snapshots of shader-written ranges, compare and copy-back after the
flight lands. Every present: one `CopyResource` of the title's plane to the back buffer plus
composition (section 4). The frame line reports both: "copies X ms Y MB" and "copying back X ms Y MB".

---

## 4. Presentation and pacing

### 4.1 Swap chain (`host.rs`)

- `presenter` (16594): `DXGI_SWAP_EFFECT_FLIP_DISCARD` (~16664), `CreateSwapChainForHwnd` (~16674),
  `MakeWindowAssociation(NO_ALT_ENTER)`, display mode from `LARP_DISPLAY_MODE`.
- Buffer count: `BUFFERS = 2` (15551) or Streamline's count (`streamline.rs:344`, `LARP_SL_BUFFERS`,
  2-8).
- Tearing: `ALLOW_TEARING` when supported, not `LARP_NO_TEARING` (~16629), and the window is not
  larger than the monitor (`TEARING`, 15567; `swap_chain_flags`, 15571).
- Present: `present_params` (15594): `LARP_VSYNC=1` -> `Present(1, 0)`, else `Present(0, ALLOW_TEARING)`.
- No frame-latency waitable object and no `SetMaximumFrameLatency` anywhere in the tree.
- `Host::present` (16285): DLSS / NR hook (~16403), frame generation (~16412), barriers, `CopyResource`
  of the title's plane (or the warped frame) to the back buffer (~16494), `planes::record` (~16506,
  extra planes such as the 4K UI composited over the scene), `overlay::record` (~16526), sent as its own
  flight via `execute_own` (~16543), then `Present` (~16571). HDR10 via `hdr.rs`.
- `queue.rs:1105` `present` (title's PresentX): base plane selection, `release_held(true)`, Reflex
  present markers around `host.present`, tracy frame mark.

### 4.2 Frame pacing (`frame.rs`)

The title sets an interval and waits on frame events (device 0x270-0x288). `set_interval` (327),
`wait` (419): the origin event increments the frame counter, `frame_mark_named`, high-rate check,
`cardmem::pressure_tick`, `mip_limits::frame`, `stall::start`, `reflex::submit_begin`. Waits use
`sleep_then_spin` (49) with a 1.5 ms spin margin. Rates above 60 (`CONSOLE_MOST_FPS`) only with the
engine clock, held back at 60 if the engine clock runs more than 1.1x for 3 s (`guard_on`, 122,
`LARP_HIGH_RATE_GUARD`; `effective_cap`, 158). `statistics` (501) returns 0.

### 4.3 Reflex (`reflex.rs`)

NVAPI Reflex markers synthesized from title events: `tick_begin`/`tick_end` (440/466) around the
title's in-game tick (hooked), `frame_built` (478), `frame_posted` (491), `submit_begin` (511),
`present_begin`/`present_end` (524/535). `LARP_REFLEX_WITH_XEFG` for XeSS FG.

### 4.4 Upscalers and frame generation

- The title calls FidelityFX through a loader; its imports are replaced (`dlss.rs` `create_context`,
  `destroy_context`, `query`, `dispatch`). The replacement answers with DLSS, FSR (AMD runtime via
  `ffx.rs`; FSR 4 / 3.1) or XeSS (`xess.rs`). `LARP_UPSCALER=off` leaves the title's own FSR.
- `sharpen.rs` RCAS/CAS after DLSS; `rr.rs` Ray Reconstruction (`LARP_RR`).
- Frame generation: `dlssfg.rs` (Streamline DLSS-G, proxies the swap chain), `fsrfg.rs` (own pacer
  thread `larp-frame-pacer`), `xefg.rs` (`LARP_XESS_FG`). `framewarp.rs` Reflex Frame Warp, experimental.
- These are already direct host calls on host resources. They are not where per-frame conversion lives.

### 4.5 Overlay

`overlay.rs`, `overlay/perf.rs`, `overlay/advisor.rs`: drawn by the layer into the back buffer during
`Host::present`.

---

## 5. Performance instrumentation that exists

### 5.1 Log lines (`host.rs` `Meter`, 15773)

- Every 5 s, `Meter::frame` (15847) logs:
  `"{fps} fps, {ms} ms/frame ({cpu} ms preparing: copies {copy_ms} ms {copy_mb} MB; {gpu} ms on the GPU;
  {back_ms} ms copying back {back_mb} MB), {draws} draws/frame; dropped per frame: ..."` (~16214).
  `cpu` = time in `Host::submit` up to the send, summed per frame (`SUBMISSION_US[0]`, 12082/12215);
  `gpu` = time title threads waited for the GPU: in late mode the settle waits (`relay_wait`, 7391),
  in sync mode the submission wait (12216). Neither is GPU execution time.
- Same cadence: `intervals_line` (15817): "times between presents over N frames: shortest, median,
  95th, 99th, longest; change from one to the next ...".
- Hitch warning per present when the interval exceeds `LARP_HITCH_MS` (default 65 ms, `host.rs:1953`): `present_ms`,
  `dlssfg_ms`, `prep_ms`, `pre_prep_ms`, `gpu_wait_ms`, `thin_wait_ms`, `reflex_ms`, `frame_wait_ms`,
  `heapfeed_ms`, `pso_wait_ms` (slots at `host.rs:1926-1935`), copies/copyback ms and MB, draws,
  pipelines being made. Overlapping samples; they do not sum to the interval.
- Window caption: "| larp N fps ..." each second (`larp-caption`).
- `card_clock_line` (1722): "GPU busy" = 100 x (1 - idle / frame time), where idle is time with no
  layer work queued on the host queues, measured from fences (`CARD_CLOCK_US`, 1475). This is queue
  occupancy, not shader utilisation.

### 5.2 F9 overlay and advisor

- `overlay/perf.rs`: F9 panel; `LARP_PERF_OVERLAY=1` shows it at start (line 53). Shows fps/ms for the
  last second, a frame-time graph, 1% and 0.1% lows over the last minute (`frame_lows`, 316: the mean
  of the slowest hundredth / thousandth of frame times, not a percentile), the longest frame, GPU busy,
  MB copied, CPU % (process, PC, busiest thread), memory, pipelines made / being made.
- `overlay/advisor.rs` `diagnose` (292-325), in order: VRAM full (98% / 95% shares, lines 69-71),
  low memory, shared memory (90%), compiling shaders, frame cap (fps >= cap x 0.95), still measuring,
  then GPU-bound if GPU busy >= 85% (`GPU_BOUND_BUSY`, 84) else CPU-bound. Because "busy" is queue
  occupancy, a frame where the GPU sits behind a CPU-side settle reads as CPU-bound, and a queue kept
  full by layer copies reads as GPU-bound.

### 5.3 Tracy and GPU timing

- `crates/larp-tracy`: feature `tracy` (off in release builds), port 8086. `zone!` everywhere,
  `zone_fine!` (per call: "list: set pipeline", "list: allocate upload") only with
  `LARP_TRACY_FINE=1`. `frame_mark` at present (308), `frame_mark_named("title frame (origin event)")`
  in `frame::wait`. `CardRow` (460): GPU zones. `submitzones.rs`: a zone per submission stage.
- `cardzones.rs`: `LARP_CARD_TIMES=1` sums GPU timestamps between list marks by pipeline / program and
  prints the heaviest forty with the frame line; also time submissions stood sent but not begun.
- `framewaits.rs` (with `LARP_CARD_TIMES`): title call times, frame-event sleep, fence signal-to-reach,
  the title's own `Sleep` loops by return address.
- `LARP_GPU_TIMING`: turns off late mode (`host.rs:5260`): every submission is waited, no CPU/GPU
  overlap. In `diagnostics` builds it also times each list and logs the slowest commands
  (`timing`, 3548). Not for measuring frame rate.
- `copystat.rs` (diagnostics feature): copy statistics per submission.
- `LARP_THIN_TRACE_MS` and `docs/cpu-replay.md`: per-submission record of the last list's translation.
  `replay-tables` replays descriptor-table decoding offline. `docs/gpu-replay.md`: GPU replay.

### 5.4 A benchmark harness from what exists

There is no per-frame CSV writer in the layer (none found). What exists:

- `scripts/verify-release-gate.ps1` (`Read-BenchResult` ~108) consumes the output of an external
  `Run-Bench.ps1` (lines like `RESULT(prologue): samples=N median=X fps`, `COLLECTED 15s+120s
  in-world`). That script is not in this repo.
- Average fps: the frame line every 5 s, or presents counted from the log.
- Lows: the "times between presents" line gives 95th/99th percentile per 5 s window, not over a whole
  run. The F9 panel gives mean-of-slowest-1% / 0.1% over a minute but only on screen. The README's
  "1% low" is p99 frame time, a different definition from the F9 panel's. Pick one and state it.
- Most reliable: PresentMon (external) on the process for per-present times over the whole run, plus
  the layer's log for prep/copy/wait breakdown at the same timestamps.
- CPU- vs GPU-bound: (a) the advisor's verdict, with the caveat in 5.2; (b) better, run the same
  scene at two internal resolutions as `docs/cpu-replay.md` describes: if fps does not move, the GPU is
  not the limit; (c) `LARP_CARD_TIMES=1` for GPU time by program, compared to the present interval;
  (d) the frame line's `ms preparing` and the hitch fields `thin_wait_ms` / `gpu_wait_ms` for the
  submit thread's split between preparing and waiting.
- Smallest addition that would make it self-contained: write each present's interval (already pushed
  to `Meter.intervals`) plus `SUBMISSION_US` and `HITCH_US` per frame to a file under an env switch.

---

## 6. Per-frame conversion inventory

Work done every frame that a native PC build of the same renderer would not do. "Load time" means it
could be done once before play; "cache" means its output could be reused across frames; "inherent"
means it follows from what the title emits and cannot go without changing the title's renderer.

| Work | Where | Thread | Could move? |
|---|---|---|---|
| Recording every list call as words, then replaying it through the list methods | `list/thin.rs` (`translate` 2685), `list.rs` METHODS | title render workers (append), `larp-list-{i}` (replay), submit thread (remainder) | Inherent while the title records console lists. The append step is already near what the console does. The replay could only be cached for lists whose content does not change frame to frame (uncertain how many; see section 7). |
| Pipeline lookup per bind (title pipeline -> host pipeline), possible wait | `pipeline.rs:959`, `pipeline/make.rs:958` | translators | Lookup stays (cheap). The wait and the creation move to load time if every pipeline is pre-made from blobs; blocked by VRAM (11.7 GB if all kept) and driver-specific blobs. |
| Root constants from console user data, delta-compared | `draw.rs` `Sent` ~3970, `bind` 5448 | translators | Inherent: the translated shaders read console user data. Already delta-skipped. |
| Descriptor table conversion: title tables (addresses into title memory) into per-draw lists of host view slots in scratch memory | `draw.rs` `table_lists` ~8954, `stage_lists` ~9006; `tablefill.rs` | translators | Inherent to the binding scheme in 2.2. Cacheable per table content (per-list caches exist; a cross-frame cache keyed by table address + version is possible where the title's fills are known via the `tablefill` detour). |
| Host view creation for descriptor records | `descriptor.rs` `copy_simple` 1928 / `mirror`; `descriptor/stage.rs` | title threads that copy descriptors | Already once per record content; repeated only when the title rewrites records. |
| Root CBV/SRV/UAV address translation (title address -> host copy + offset), unaligned CBV copies to scratch | `draw.rs` `root_view` 3823, `view_bias` | translators | Inherent (every root view is a title address). The unaligned-CBV copy could go if the title's constant allocator were patched to 256-byte alignment (call-site patch). |
| Vertex / index buffer address translation | `draw.rs` `input_buffers` 5298 | translators | Inherent; cheap per draw. |
| Render target / depth binding from title view records | `draw.rs` `targets_used` 5383, `resource.rs` | translators | Cacheable per view record; depth+UAV twin copies are inherent to host format limits. |
| Rect-list expansion, quad-mask variant switch | `draw.rs` `draw` 10511 | translators | Rect lists inherent (no host primitive). Quad-mask variants could be pre-made at load time. |
| ExecuteIndirect argument copy and clamp on GPU | `indirect.rs`, `draw.rs:10785` | translators (record), GPU (run) | Inherent while argument buffers are title memory with console layouts; small. |
| Barrier conversion (enhanced barriers, buffer -> global, layout fixes, pipeline syncs -> global barriers) | `barriers.rs`, `list.rs:1115`, `2192-2213` | translators | Mostly 1:1 already. Buffer -> global is inherent while title buffers live in shared host copies. |
| Resource state tracking for layer copies (bracket / record_textures around copies, cross-queue ordering) | `barriers.rs`, `queues.rs`, `host.rs` `order` | submit thread, relay | Inherent to the shadow-copy model; would vanish only if the GPU read title memory directly. |
| Cutting lists at memory-value waits / writes | `list.rs:511`, `604` | submit thread | Inherent: the title syncs queues through memory values; D3D12 has fences only. |
| Write-watch query of title memory each submission | `watch.rs:768`, `host.rs:11628` | submit thread | Inherent to unified-memory emulation. Could be reduced by hooking the title's CPU writers to known ranges (the `heapfeed` hooks already do this for the graphics heap). |
| Copies of dirty title ranges into host copies (buffers, constants, vertex data, upload blocks) | `shadow.rs`, `host.rs` Steps/Flush/Sends | submit thread, `larp-wide-{i}` | Inherent: the title writes GPU data with the CPU every frame. Could be cut by redirecting specific title allocators to upload heaps the GPU reads directly (call-site patches; `wcheap.rs`, `heapfeed.rs`, `pieces.rs` are the precedent). |
| Snapshots of shader-written ranges, compare after, copy back to title memory | `host.rs` Snapshots, `copyback.rs`, relay | submit thread, `larp-relay` | Inherent where the title CPU reads GPU results from its memory. Could shrink to ranges the title actually reads, if those were known (per call site). |
| Flight landing, fence signal emulation, settles | `host.rs` `relay_worker` 7415, `settle` 11426 | `larp-relay`, `larp-land`, title threads at settles | Inherent to running console fence semantics over host fences plus copy-back. |
| Texture events: describe, read and detile title bytes, upload | `texevents.rs`, `texture.rs:553`, `detile_gpu.rs` | `larp-textures-{i}`, drain | Per streamed texture, not per frame; could be precomputed offline (detiled, re-encoded assets on disk) at the cost of a large cache. |
| BCPack decode | `larp-hle` `dstorage.rs`, `store.rs` | DirectStorage workers | Already cached on disk (`LARP_DSTORAGE_CACHE_GB`); misses decode on CPU. Could be done fully ahead of time. |
| RT acceleration structures: prebuild sizes, builds, rehydrate as full builds | `bvh.rs`, `rt.rs` | title threads / translators | Rehydrate (console serialized BVH) cannot be loaded on PC; full builds are inherent. |
| Present: copy title plane to back buffer, composite UI planes, overlay | `host.rs` `present` 16285 | submit thread | A native build renders into the back buffer. Could be removed by aliasing the title's plane to a swap chain buffer (uncertain feasibility; the title owns its plane allocations). Cost is one full-screen copy plus one blend per extra plane. |
| Host list pool and recycling | `list.rs` IDLE ~327-352, `lander` 7303 | `larp-land` | Already pooled (comment: ~100 host lists a frame; "104 host lists made 21.2 ms" before the pool). |
| Frame-event emulation and pacing | `frame.rs` | title submit/update threads | Inherent (title waits on console frame events); cheap. |

Not per-frame any more (done once, cached): shader translation (2.4), host view per descriptor record
content, pipeline creation from blobs after first use (except the release / re-create of graphics
pipelines, 2.5).

---

## 7. What "native" can and cannot mean here

### 7.1 The constraint

The title's renderer is compiled for the console. Each frame it:

1. records D3D12.X calls whose arguments are console objects: 32-byte descriptor records in its own
   memory, tables by address, root views by raw address, pipelines holding GFX10 code;
2. writes GPU data (constants, vertex data, upload blocks, descriptor records, indirect args) with its
   CPU into ordinary memory, expecting the GPU to read it in place;
3. reads GPU results back from the same memory and syncs queues through memory-value waits and writes.

None of these has a direct D3D12 PC equivalent. A layer has to turn (1) into host bindings per draw
and keep (2) and (3) coherent per submission. That is the per-frame conversion in section 6, and it
is a consequence of the title's code, not a gap in the layer. "Every hot-path call hitting D3D12
directly" is not reachable without changing what the title emits.

### 7.2 Realistic now (no renderer rewrite)

- Ahead-of-time shaders: done. `prepare-shaders` fills the same cache with the same key. Must run on
  the user's machine (key includes GPU limits, vendor, translator build).
- Ahead-of-time pipelines: blobs, created-list replay and the warm manifest exist. Missing:
  `prepare-shaders --prepare-mode full` builds stub pipelines, not the title's real descriptions; a
  pass that replays the recorded pipeline descriptions (`pipeline/created.rs`) into blobs before first
  launch would remove most first-run pipeline stalls. Blobs are driver-specific; a driver update means
  a rebuild. Pre-making everything resident is ruled out by memory (11.7 GB measured), so some
  blob-to-pipeline loads stay at first draw.
- Pre-making quad-mask variants with their base pipelines (cheap compared to draw drops).
- Fewer copies by patching title call sites: redirect specific title allocators (per-frame constant
  rings, upload blocks, streamed buffers) so their memory is host upload heap the GPU reads directly,
  as `heapfeed.rs`, `wcheap.rs`, `pieces.rs` and the hook table in `crates/larp-game/src/hooks.rs`
  (per-build RVAs and byte signatures) already do for some. Each one removes write-watch and copy
  cost for that range. This is the main lever on "ms preparing: copies".
- Narrower copy-back: only for ranges the title CPU actually reads, found per call site.
- Caching descriptor-table conversion across frames, keyed by table address and a version bumped by
  the `tablefill` detour and `copy_simple`. Per-list caches exist; cross-frame reuse does not.
- Offline asset preprocessing: BCPack decode and detiling into a disk cache (the DirectStorage store
  already does the first half).

### 7.3 Possible but uncertain payoff

- Caching translated command streams. Only lists whose words, tables, constants and addresses repeat
  exactly frame to frame could replay a recorded host bundle. Most lists carry per-frame constants
  and rotating upload addresses, so the hit rate is probably low (uncertain; no measurement exists).
  Host bundles cannot take descriptor-heap changes and have their own limits. Would need a
  per-list content hash first, to measure.
- Aliasing the title's presented plane to the swap chain buffer to remove the present copy.
- Making the title's root views 256-byte aligned by patching its constant allocator, to remove the
  unaligned-CBV scratch copies.

### 7.4 Needs a renderer rewrite (or a native build)

- Removing per-draw binding translation entirely: requires shaders compiled against a PC binding
  model and a renderer that binds PC descriptors, i.e. the title's render code rebuilt for PC.
- Removing write-watch, snapshot and copy-back: requires the title to allocate GPU-visible memory
  through PC heaps and not read GPU results from shared memory without explicit readbacks.
- Removing list cutting and fence emulation: requires the title to sync with fences instead of memory
  values.
- Native shaders: the translator turns GFX10 code into DXIL; the result is correct but not
  what a PC compiler would produce from source. Replacement HLSL (`shaders/replace`) is the per-shader
  path and keeps the translation's interface.
- Loading console-serialized acceleration structures.

### 7.5 Where time goes, as the code's own notes put it

- thin.rs header: before thin lists, recording threads spent 72% of their time in larp and the driver.
- CHANGELOG: host lists per frame cut from 152.5 to 78.
- README: city "CPU Frame Prep" 3.9 ms on a Ryzen 5 7600 (definition in the bench script, not in this
  repo; probably the frame line's `ms preparing`, uncertain).
- `host.rs` `late()` doc: an earlier slow frame of 446 ms was 134 ms preparing, 194 ms waiting,
  78 ms copying back. Late mode was the fix for the waiting part.

Practical order: (1) real-pipeline prewarm and keeping graphics pipelines from being released and
re-created at first draw, (2) allocator redirects for the largest per-frame copy sources, found with
`LARP_CARD_TIMES`, the copy fields of the frame line and `copystat`, (3) a per-list content hash to
learn whether stream caching is worth building. Each step reduces conversion; none of them makes the
title's renderer native.
