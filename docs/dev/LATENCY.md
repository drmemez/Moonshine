# LATENCY

The brief's target: input-to-screen latency at or below a native D3D12 PC game at the same frame rate, shown with numbers. No numbers yet: this page maps the path from a key or a mouse move to the screen, says what each stage can add, and lists how it will be measured. Sources are the code paths named in each row.

Last updated 2026-12-16.

## The path

| Stage | What happens | Added latency, worst case | Native PC game | Source |
|---|---|---|---|---|
| Mouse look | Raw `WM_INPUT` deltas are added to the game's camera inside its own look update, on a raw-input thread. Not routed through the virtual pad. | None beyond the game's own read point | same | `larp-hle/src/mouselook.rs` |
| Keys, mouse buttons, pads | A poll thread reads them every 4 ms on fixed deadlines and fills the virtual pad the game reads. 8 ms beside a raw PlayStation pad. A key or mouse button that changes starts a read at once (the raw-input thread wakes the poll), so only pads wait for the schedule. | Keys and mouse buttons: the wake-up, under 0.5 ms on this PC's timer measurements. Pads: up to 4 ms (8 ms with a raw PlayStation pad) | 0 to one game tick: games read input at the start of their tick | `larp-hle/src/modules/gameinput.rs` (`FAST_POLL`) |
| Native keyboard actions | Nine PC actions (headlights, quick throw, dive...) are written into the game's control system on its own input thread. | None beyond the poll above | same | `larp-hle/src/native_actions.rs` |
| Game tick to GPU submission | The game's own CPU work, plus the runtime turning its command lists into desktop D3D12 ("preparing" in the log). | the translation time: about 3-6 ms in the city in John's 30 FPS session (BASELINE.md) | 0: a PC build submits its own lists | `larp-gpu` list replay, BASELINE.md |
| Frames waiting to be shown | NVIDIA with Reflex On: the driver starts each frame's tick as late as the card allows, so almost no frames wait. AMD and Intel: DXGI lets up to 3 frames queue, unless the frame queue limit is on (1 or 2). | NVIDIA with Reflex: about 0. AMD/Intel: up to 3 frames (25 ms at 120 FPS) when the GPU is the limit; 1 or 2 with the limit | same with Reflex or a waitable swap chain | `larp-gpu/src/reflex.rs`, `framequeue.rs`, RESEARCH R3 |
| Present | Flip model, tearing allowed unless V-Sync is on. The game's image is copied into the back buffer first (one full-screen copy). | under 1 ms for the copy | 0 for the copy | GRAPHICS.md 4.1 |
| Frame limiter | Sleeps, then spins the last 1.5 ms so frames start on time. It delays the start of the next tick, not the display of a finished frame. | none added to a frame already rendered | same | `larp-gpu/src/frame.rs` |

## What this build changed

- Poll period 8 ms to 4 ms, on fixed deadlines and at above-normal priority (0e7b7c1). Halves the worst case for keys, buttons and pads.
- Keys and mouse buttons wake the poll as they change (d798f53): the raw-input thread that already carries mouse look also takes the keyboard's raw input, when no other part of the process has it, and each key or button event starts a read. The schedule is kept for pads. Off: Advanced > Instant key reads, or `LARP_INPUT_WAKE=0`.
- Presets use Reflex On instead of Boost (66189e6): the same queue limit, without holding the GPU at full clocks.

## Known gaps, in order

1. **AMD and Intel queue depth.** Up to 3 frames can queue. This build has a fix behind a switch (ee01bf8): Advanced > Frame queue limit, or `LARP_FRAME_QUEUE=1|2`. The game tick waits, where Reflex would sleep, while more presented frames than that are unfinished on the card. Off by default until tested: on John's PC only with Reflex off (TESTPLAN), then by someone with an AMD or Intel card.
2. **Translation time** sits between the game's tick and the GPU. Every millisecond cut there (P1, P3) is also a millisecond of latency.
3. **Pad poll period.** Keys and mouse buttons no longer wait for it (d798f53). Pads still do, up to 4 ms; XInput has no event to wake on, and a pad's own report interval (8 ms for many wireless pads) is the larger part. Worth lowering only if run 4's numbers show it.

## How it will be measured

- NVIDIA: the runtime already sends Reflex markers, so NVIDIA FrameView's PC latency column can read them (FrameView is a separate download: needs John's OK, like PresentMon). Compare at the same scene and cap with a native D3D12 game on the same PC (GTA V Enhanced, if John owns it, is the natural comparison).
- Any GPU: PresentMon's click-to-photon estimate, if John agrees to it (open question 1 in PROGRESS.md).
- Each run states the cap, the preset, Reflex mode and the GPU.
