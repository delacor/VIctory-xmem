# When it does not work: symptom → cause → fix

Each entry is something seen in a real run, what it turned out to be, and the
switch or setting that fixes it. Nothing here is a guess: the evidence is in
the log line quoted with it.

## The window stays white and nothing draws

**Log:** `no host D3D12 device; command lists will not run error=Ungültiger
Parameter. (0x80070057)` and `frame presented … draws=N drawn=0`.

**Cause:** Wine is loading its own `d3d12.dll`/`dxgi.dll` instead of the
vkd3d-proton and DXVK builds, and its DXGI falls back to a generic adapter
(`ATI Radeon HD 5600 Series` is wine's table entry, not your card), on which
`D3D12CreateDevice` fails with `0x80070057`.

**Fix:** make the prefix use the real ones, then check that the log names your
card:

```sh
wine reg add 'HKCU\Software\Wine\DllOverrides' /v d3d12     /d native,builtin /f
wine reg add 'HKCU\Software\Wine\DllOverrides' /v d3d12core /d native,builtin /f
wine reg add 'HKCU\Software\Wine\DllOverrides' /v dxgi      /d native,builtin /f
```

`host D3D12 adapter adapter="<your card>"` must appear, followed by
`host D3D12 device ready`.

## Everything is slower than it should be, and textures stall

**Log:** `unified memory: the CPU reaches too little of the card's own memory
(resizable BAR off); title memory stays in RAM mb=256`.

**Cause:** Resizable BAR is off, so the CPU can reach only a 256 MiB window of
the card. The whole point of the mapped-memory design is that the CPU and GPU
share title memory; without rBAR it degrades to copying through that window.
Measured here: texture read-back fell from 93 MB/s to ~2 GB/s once rBAR was
on, and the texture-refresh wall time per frame from 136 ms to under 1 ms.

**Fix:** in the BIOS, enable **Above 4G Decoding** and **Re-Size BAR Support**
(or "Smart Access Memory"), keep CSM off (UEFI boot), save, reboot. Confirm:

```sh
lspci -s <your gpu> -vv | grep Region
```

`Region 0: … [size=16G]` on a 16 GB card, not `[size=256M]`. After that the log
should say `the card reads and writes title memory where the title has it`.

## The frame rate collapses to a few frames a second after an update

**Log:**

```
shaders from the cache and translated so far hits=0 misses=147
host pipeline library … saved bytes=0 early=4783 made=1673 loaded=95
draws without a host pipeline: 2603 … 3261 being made
```

**Cause:** a cold cache. Both caches are keyed on a fingerprint that includes
the shader translator and the driver, so updating the tree (or the driver)
invalidates them and everything is compiled at run time. It is not a
regression: the same scene at a warm cache runs at the title's rate.

**Fix:** let it warm, once per change:

```sh
./run.sh warm     # makes the host pipelines ahead of time; resumable, hours
```

or play: `VICTORY_WARM=0` opens at once and fills the cache as it goes, which
is slow for the first while. `hits=` rising and `being made` falling to 0 means
it is warm.

## Series S crashes at the loading screen (0xc0000094, +0x28f03e8)

**Log:** `unhandled exception 0xc0000094 at victory-image-….dll+0x28f03e8`,
after a burst of `first bind pipeline … stage="mesh"`, usually 1–2 minutes in.

**Cause:** an integer divide by zero in the title. On Series S its upscaler
picker chooses the console's FidelityFX
(`amd_fidelityfx_upscaler_xbox.dll`), which the host policy refuses; the FSR
passes then report a jitter phase count of 0 and the title divides by it.
`victory-loader/src/resolution.rs` documents this exact address.

**Fix:** keep the title's own upscaler on Series S:

```sh
VICTORY_UPSCALER=6
```

`VICTORY_FSR_HOST=1` serves FidelityFX on the host instead. Series X at the
same output does not hit it, which is a quick way to tell this crash from the
next one.

## The HUD is far too large and overlaps itself

**Log:** `resolution: the settings' defaults (interface plane) …` with no
plane patched.

**Cause:** the title lays its interface out one to one on a 3840×2160 canvas.
At a smaller output it is drawn too large — half again at 2560×1440, twice at
1920×1080 — and overlaps itself.

**Fix:** give it the plane of its own:

```sh
VICTORY_UI_PLANE=3840x2160
```

The log then shows `interface plane 3840x2160` patched and `compositing two
planes (overlay active)`; the interface is composed over the scene at the right
size while the scene stays at the output size.

## Audio and picture drift apart

**Cause:** the frame clock ticked at a fixed 10 ms whatever the title asked
for, so video advanced up to three times faster than the audio the host plays
in real time. The world asks 33.333 ms, the menus 16.667.

**Fix:** current trees follow the title's own interval by default. On an older
tree:

```sh
VICTORY_FRAME_INTERVAL_MS=title
```

Check with `frame interval interval=33.333ms title=33.333ms` in the log — both
numbers should match.

## Streaming waits that are much longer than the reads

**Cause:** the DirectStorage worker pool was a fixed eight threads, whatever
the machine, and saturated: on a 16-thread host it ran 7.48 of 8 busy with 883
reads queued, and the wait from the title's `Submit` to a worker starting a
read was 289 ms at the 90th percentile and 1451 ms at the 99th — while the
reads themselves took 0–2 ms.

**Fix:** with the pool fix (pull request #334) the pool is the machine's own
core count, and `VICTORY_DSTORAGE_WORKERS=<n>` overrides it. `VICTORY_DSTORAGE_LOG=<file>`
writes a line per read with the submit, start and end timestamps, which is how
the wait was separated from the read.

## Reading the log at all

`VICTORY_LOG=info,victory_hle=debug` turns on the once-a-second and once-every-
five-seconds counters quoted above. For a stall, add:

| switch | what it adds |
|---|---|
| `VICTORY_LONG_FRAME_MS=50` | every frame over that, with its list calls, list time and texture waits |
| `VICTORY_TEXTURE_COSTS=1` | the refresh's stages: reading, hashing, detiling, copying |
| `VICTORY_FAULT_SLOW_MS=2` | guard faults over that, split into open, lock, texture, descriptor |
| `VICTORY_GUARD_SLOW_MS=3` | holds of the guards lock over that, and where they were taken |
