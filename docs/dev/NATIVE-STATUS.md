# NATIVE-STATUS

How much code still sits between the game and Windows, against the brief's four stages (MISSION.md section 3). Detail lives in ARCHITECTURE.md section 9 (every non-native piece) and GRAPHICS.md sections 6 and 7 (per-frame graphics work). This page is the scoreboard; it shrinks only when a piece is actually removed.

Last updated 2026-12-16. Nothing on this page has moved yet: the work so far was measurement, controls and pacing.

## Summary

| Stage | Goal | State | What blocks it |
|---|---|---|---|
| 1 | Every hot-path call goes straight to Windows and D3D12; nothing converted per frame | Not reachable as written (decision D4) | The game's renderer records console GPU work every frame: descriptor tables by address, root views by raw address, GPU data written by the CPU into shared memory, queue syncs through memory values. Something has to turn that into desktop D3D12 every frame. We can shrink it; only a PC build of the renderer removes it. |
| 2 | Shaders, pipelines and assets converted once, stored on disk | Partly done upstream | Shaders: done (translated once, cached, `prepare-shaders`). Pipelines: driver blobs exist, but preparation builds stand-ins, not the game's real pipeline descriptions, so first use still builds and can stall up to 500 ms (milestone P1). Assets: BCPack decode has a disk cache; detiling happens when each texture streams in. |
| 3 | Every Xbox system library replaced by our own Windows implementation, linked in | Mostly done upstream, by interception rather than linking | Console libraries (`xmem`, `xgameruntime`, `gameinput`, `d3d12_xs`, ...) are already implemented by the runtime; most Windows calls pass straight through. "Linked in rather than intercepted" would mean rewriting the game's import table at build time instead of at load: same code path, no speed difference. |
| 4 | Static recompilation into a standalone Windows binary | Dropped as a goal (decision D3) | The game's CPU code already runs natively: same x86-64 instructions, no emulation. Recompiling it changes nothing that matters (RESEARCH R1). |

## Stage 1: what runs every frame, and what can shrink

From GRAPHICS.md section 6. "Shrinkable" means a known change reduces it without touching the game's renderer.

| Per-frame work | Shrinkable? | How | Milestone |
|---|---|---|---|
| Replaying each recorded command list into desktop D3D12 | Only for lists that repeat exactly | A per-list content hash first, to learn how many repeat | later, after P3 profile |
| Pipeline lookup and, on first use, building or waiting | Yes | Build the game's recorded pipelines before play; keep graphics pipelines instead of releasing and rebuilding | P1 |
| Descriptor table conversion | Yes, partly | Cache across frames by table address and a version the existing hooks bump | after P3 |
| Unaligned constant buffer copies | Yes, maybe | Patch the game's constant allocator to 256-byte alignment | after P3 |
| Write tracking and copies of game-written GPU data | Yes, per allocator | Point the largest per-frame allocators at upload memory the GPU reads directly (as `heapfeed`, `wcheap` and `pieces` already do for some) | P3 finds the largest |
| Copy-back of GPU results into game memory | Yes, partly | Copy back only ranges the game's CPU actually reads | after P3 |
| Present: copy the game's image into the swap chain | Maybe | Render straight into the swap chain buffer, if the game's plane can be aliased | uncertain |
| Fence emulation, list cutting at memory waits | No | Inherent to how the game syncs its queues | none |
| Frame-event emulation and pacing | No, and cheap | The game waits on console frame events | none |

## Windows behaviour (brief: "behave like a native title to Windows")

| Area | State | Source |
|---|---|---|
| DPI | Window placement runs per-monitor DPI aware (v2) around its own calls | `larp-gpu/src/host.rs` (`SetThreadDpiAwarenessContext`) |
| Window and focus | Borderless, windowed, Alt+Enter; topmost only while focused; quiet cap while unfocused (this build) | ARCHITECTURE 9.2, `frame.rs` quiet caps |
| Audio | The game's own mixer to WASAPI through the host; XMA and Opus decoded by the runtime | ARCHITECTURE section 4 |
| Input | Keyboard, mouse and pads merged into the game's input device by the runtime; native keyboard actions for nine bindings | ARCHITECTURE section 6, `native_actions.rs` |
| Game Mode, overlays, capture tools | Not checked yet | TESTPLAN: add once runs 1-3 are back |

## Console assumptions still fixed

ARCHITECTURE.md 9.7 lists them all. The ones that matter most for the goals:

- Frame events emulate the console's 60 Hz. Caps above 60 are paced by the runtime and guarded (D2); whether every game system keeps time above 60 is what TESTPLAN run 2 checks.
- Streaming pool and category budgets are console constants; the runtime can lower them, never raise them. Raising them is the brief's "above-console quality" and needs the game's budget code found first.
- The output resolution list is the game's own; sizes outside it need the ultrawide patches.
- Up to 8 recording threads (5 on console), capped by a byte-wide slot mask in the game.
