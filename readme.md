<div align="center">

# <img src="assets/linux/icon-32.png" alt="Velocut"> VeloCut

**A fast, native desktop video editor written in Rust.**

![Rust](https://img.shields.io/badge/Rust-1.87+-orange?style=flat-square&logo=rust)
![Windows](https://img.shields.io/badge/Platform-Windows-blue?style=flat-square&logo=windows)
![Linux](https://img.shields.io/badge/Platform-Linux-yellow?style=flat-square&logo=linux)
![macOS](https://img.shields.io/badge/Platform-macos-silver?style=flat-square&logo=apple)
![License](https://img.shields.io/badge/License-MIT-green?style=flat-square)
![egui](https://img.shields.io/badge/UI-egui%200.34-purple?style=flat-square)
![FFmpeg](https://img.shields.io/badge/FFmpeg-static-red?style=flat-square)
<img src="assets/screenshot.png" alt="Velocut" width="80%">

[Download v0.1.8 (Windows)](https://github.com/Eric-Lautanen/velocut/releases/latest)

</div>

---

## What is VeloCut?

VeloCut is a native desktop video editor built entirely in Rust. It targets the gap between heavyweight professional editors and simple clip trimmers — fast to launch, lightweight on resources, and designed for direct, keyboard-friendly editing workflows.

The UI is built with [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/egui/tree/master/crates/eframe). All media decoding and encoding is handled by a custom-forked [ffmpeg-the-third](https://github.com/eric-lautanen/velocut-ffmpeg-the-third) binding against a statically compiled FFmpeg with D3D11VA hardware acceleration.

---

## Features

- **Multi-track timeline** — Four lanes (V1/A1/V2/A2) with drag-and-drop from the media library. Clips can be freely dragged between tracks after placement — video clips snap to V-rows (even), audio clips snap to A-rows (odd). A blue lane highlight shows the target row during cross-track drags. Edge-snapping against neighbors uses the target row, not the original. Video rows are sequenced rather than free: a library drop lands at the row's end and a drag that would leave a gap closes it (`resequence_row` / `SettleSequence`), so V-row clips stay butt-joined — transitions need a shared boundary, and preview, playback and `build_encode_plan` all resolve "what is on screen" through `clip_query::video_segments`, where an upper-lane (V2) clip covers V1 for its own span and the audio follows the visible clip. Audio rows keep free placement
- **Real-time scrubbing** — Four-tier scrub system: instant nearest-cached frame (L1), per-pixel 320px exact decode (L2), 2s coarse prefetch (L2b), and 150ms idle HQ native-resolution precise frame (L3)
- **Smooth playback** — Dedicated six-frame buffered playback pipeline, PTS-gated and clocked by `stable_dt` for accurate audio/video sync
- **Hardware acceleration** — D3D11VA GPU-accelerated decode for H.264, HEVC, VP9, AV1, and MPEG-2 (including P010LE 10-bit); automatic CPU fallback. HW encode in priority order: AMF (D3D11) → NVENC (CUDA) → VAAPI → VideoToolbox → libx264. `probe_hw_encode_capabilities()` probes at startup so the export UI can annotate resolution options. SW encode capped at half logical CPUs, `preset=medium` to stay responsive at 2K/4K
- **Waveform display** — 4000-column waveform overlays on audio/video clips, rendered at clip pixel width with per-clip gain visualization and fade envelope lines (amber ramp lines, blue silence zones)
- **Per-clip volume & fades** — dB-space volume slider per clip (−60 to +6 dB) with visual waveform gain feedback. Per-clip fade in/fade out controls with independent ramp duration and anchor (silence delay before fade-in ramp; silence tail after fade-out ramp). All four envelope parameters are visualized live on the waveform and applied at both playback and export
- **Transitions** — Cut, Crossfade (dissolve), Dip to Black, Dip to White, Iris (circular aperture), Wipe (left-to-right feathered bar), Push (hard-displacement slide), Barn Doors, and Clock Wipe between clips with configurable duration. Blend rendered via rayon-parallelised RGBA `apply_rgba` (playback/scrub) and stride-aware YUV420P `apply` (encode). New transitions register in one line via the `declare_transitions!` macro. Per-clip color filters are inherited by transition overlap frames in the encode path — outgoing clip's filter applies to tail frames, incoming clip's filter applies to head frames. A transition is a real crossfade: both clips keep playing at their natural timeline positions through the zone, so each brings D/2 of handle material from outside its trim (post-roll for the outgoing clip, pre-roll for the incoming one) and neither picture freezes. Its audio crossfades across the whole zone with equal-power gains, matching the picture. A clip with no handle on one side (it starts at frame 0, or ends at the end of its file) holds that side's first/last frame for the part it cannot cover
- **Transition playback** — Live blend playback across clip boundaries: dedicated `ActiveBlend` state machine in the pb thread with lazy decoder_b open, `held_blend` freeze during skip-burn window, and forced-size matching for mixed-resolution clips
- **Color filters** — 15 presets (None, Cinematic, Vintage, Cool, Vivid, Black & White, Faded, Golden Hour, Night Blue, Punchy, False Color, Infrared, Mist, Noir, Teal & Orange) plus manual brightness/contrast/saturation/gamma/hue/temperature sliders. Applied at every rendering layer: playback RGBA path, scrub RGBA path, and YUV420P encode path. Filters are also applied during transition overlap frames at export — each side inherits its clip's filter
- **Multi-clip import** — Batch import from file dialog or drag-and-drop onto the window
- **Library management** — Thumbnail card grid with multi-select (Ctrl, Shift, Ctrl+A), drag-to-timeline, right-click context menu
- **Export** — H.264/MP4 encode at 480p/720p/1080p/1440p/2160p, 24/30/60 fps, with live progress bar and per-job cancellation
- **Frame save** — Export any single frame to PNG from the preview panel (first frame of clip, playhead frame, last frame of clip)
- **Undo/Redo** — 50-level snapshot-based undo with runtime field preservation (playback, encode state unaffected by undo)
- **Session persistence** — Project state saved and restored between launches via eframe storage
- **Project reset** — Two-stage ⊘ Reset button with 5-second confirmation window and ordered 8-step teardown
- **Proactive memory management** — Two-stage idle memory manager: Stage 1 (2s scrub idle) evicts frame buckets outside ±5s of the playhead; Stage 2 (30s deep idle) flushes all decoded frames, scrub and playback textures, and egui Memory
- **Cross-platform windowing** — Native OS window decorations with taskbar icon fix for Windows borderless compatibility

---

## Platform

| Platform | Status |
|----------|--------|
| Windows (MINGW64) | ✅ Supported |
| Linux | 🛠️ Built, untested |
| macOS | 🛠️ Built, untested |

---

## Workspace Structure

```
velocut/
  Cargo.toml               ← workspace root; shared [workspace.dependencies]
  assets/                  ← fonts, icons
  crates/
    velocut-core/          ← pure data & contracts (no UI, no FFmpeg)
    velocut-media/         ← FFmpeg worker threads (no egui)
    velocut-ui/            ← egui app + binary entry point
```

**Dependency rules:** `velocut-ui` → `core` + `media` · `velocut-media` → `core` · `core` and `media` → no egui

---

### velocut-core

Pure data types and contracts shared across the workspace. No UI, no FFmpeg.

| File | Purpose |
|------|---------|
| `state.rs` | Serializable `ProjectState`: library clips, timeline clips, playback state, encode status, transitions. Runtime-only fields marked `#[serde(skip)]`. `TimelineClip` carries `volume: f32`, `audio_muted: bool`, `linked_clip_id: Option<Uuid>`, `fade_in_secs`, `fade_in_start_secs`, `fade_out_secs`, `fade_out_end_secs`. |
| `commands.rs` | `EditorCommand` enum — every user action emitted by UI modules and dispatched by `app.rs::process_command()`. Key variants: `SetTransition`, `RemoveTransition`, `SetCrossfadeDuration`, `ClearProject` (8-step), `PushUndoSnapshot`, `Undo`, `Redo`, `ExtractAudioTrack`, `SetClipVolume`, `SetClipFadeIn`, `SetClipFadeInStart`, `SetClipFadeOut`, `SetClipFadeOutEnd`, `SetClipFilter`, `RenderMP4`, `CancelEncode`, `SaveFrameToDisk`, `RequestSaveFramePicker`. |
| `media_types.rs` | `MediaResult` variants: `Duration`, `Thumbnail`, `Waveform`, `VideoSize`, `VideoFrame`, `FrameSaved`, `AudioPath { id, path, trimmed_offset, generation }` — `generation` is the WAV-extraction epoch (issued per library id by the worker on every extraction request); the ingest rejects a result stamped with anything but the id's latest generation, because superseded extractions can carry different content windows while `trimmed_offset` drives the `wav_seek_t` math, `Error`, `EncodeProgress`, `EncodeDone`, `EncodeError`. `PlaybackFrame { data, timestamp, id, width, height, generation }` for the dedicated playback channel — `generation` is the playback-session epoch (bumped on every Start/StartBlend/Stop) the UI checks to reject old-session frames that would otherwise pass the id+timestamp gates with the wrong-blend alpha. `TransitionScrubRequest` for in-process scrub blend. `PlaybackTransitionSpec` passed to `start_blend_playback` — carries `blend_start_ts`, `alpha_start`, `invert_ab` for correct clip_a/clip_b AB mapping on both sides of the transition zone. |
| `transitions/mod.rs` | `declare_transitions!` macro — single registration point for all transitions. Generates `TransitionKind` enum, registry, and module declarations. `TransitionType { kind, duration_secs }` is a plain struct (not an enum) — shape never changes when transitions are added. `registered()` for UI iteration; `registry()` for O(1) encode lookup. Current transitions: `Crossfade`, `DipToBlack`, `DipToWhite`, `Iris`, `Wipe`, `Push`, `BarnDoors`, `ClockWipe`. `Cut` has no entry — callers short-circuit on `Cut`. **`TransitionKind` variants are serialized — never rename or remove without migration.** |
| `transitions/helpers.rs` | Pure math utilities for transition implementors: easing curves (`ease_in_out`, `ease_in_out_cubic`, `ease_in_out_sine`, bounce, elastic, linear), plane layout (`split_planes`, `chroma_dims`, `y_len`, `uv_len`), buffer utils (`blend_byte`, `blend_byte_fixed` (+ `fixed_weight` / `fixed_inverse`), `blend_buffers`, `alloc_frame`, `lerp`, `clamp01`), spatial helpers (`norm_xy`, `center_dist`, `wipe_alpha`), and plane sampling (`sample_plane`, `sample_plane_clamped`). `rayon` is a direct dep of `velocut-core` — `apply_rgba` impls use `par_chunks_mut` for row parallelism. |
| `helpers/time.rs` | `format_time(s)` → `MM:SS:FF` (30 fps) used on the timeline ruler and preview transport. `format_duration(s)` → `H:MM:SS / M:SS / S.Xs` used in the library grid. |
| `helpers/geometry.rs` | `aspect_ratio_value(ar)` and `aspect_ratio_label(ar)` — shared between `export_module.rs` and `video_module.rs`. |
| `filters/mod.rs`, `filters/helpers.rs` | Per-clip colour filter system, built like `transitions/mod.rs`: `declare_filters!` declares the presets and `FilterParams::from_preset()` supplies their values, so adding a preset touches no other file. `FilterParams` lives on every `TimelineClip` and `is_identity()` lets the playback, scrub and encode paths skip untouched clips at zero cost. |
| `windows.rs` | Workspace-wide Windows FFI helpers, centralising extern blocks that used to be duplicated in `worker.rs` and `main.rs`. Every function is `#[cfg(windows)]` — a no-op elsewhere, so callers need no cfg gates. Covers thread priority (`THREAD_PRIORITY_BELOW_NORMAL` for the encode and playback threads) and the other small kernel32 calls. |

#### Transition Implementations

Each transition implements both `apply` (packed YUV420P, encode path) and `apply_rgba` (packed RGBA, playback/scrub path — must use `par_chunks_mut` via rayon and be stateless across rows):

| Transition | Effect |
|---|---|
| `Crossfade` | Per-byte linear dissolve. `blend_byte(a, b, ease_in_out(alpha))` on the YUV path; `apply_rgba_into` hoists one fixed-point weight per frame and blends all four channels with `blend_byte_fixed` over 4096-byte rayon blocks. |
| `DipToBlack` | First half: `blend_byte(a, black, ease_in_out(alpha×2))`. Second half: `blend_byte(black, b, ease_in_out((alpha−0.5)×2))`. YUV black = Y=0, U=128, V=128 (not all-zeros — blending toward 0 in UV produces green, handled per-plane). |
| `DipToWhite` | Mirror of DipToBlack toward white. YUV white = Y=255, U=128, V=128. `split_planes` + per-plane loop in `apply`; `par_chunks_mut(4)` in `apply_rgba`. |
| `Iris` | Circular aperture expanding from center. `center_dist(nx, ny)` vs eased radius. `wipe_alpha(radius, dist, FEATHER=0.04)`. `ease_in_out_cubic`. `MAX_RADIUS=0.75` (∼corner distance). Chroma planes processed at (w/2 × h/2). |
| `Wipe` | Left-to-right bar sweep. Bar position = `ease_in_out(alpha)`. Per-pixel: `blend_byte(b, a, wipe_alpha(nx, edge, FEATHER=0.02))` — note b/a order so wa=0 → frame_b (left of bar, already revealed), wa=1 → frame_a. |
| `Push` | Hard pixel displacement, no blending. `ease_in_out_cubic`. frame_a exits left (source_x = px + shift_a), frame_b enters right (source_x = px − boundary). Chroma boundary and shift halved for UV planes. |
| `BarnDoors` | Center-split: left half of frame_a slides left, right half slides right, revealing frame_b in the gap. `ease_in_out_cubic`. slide = `t × width/2`. Chroma: c_slide = slide/2, c_half = (uw/2). Hard pixel copy, no blending. |
| `ClockWipe` | Sweep hand rotates clockwise from 12 o'clock. `clock_angle(nx, ny)` = `atan2(ny−0.5, nx−0.5) + π/2`, rem_euclid(2π). Sweep = `ease_in_out_cubic(alpha) × 2π`. `wipe_alpha(sweep, angle, FEATHER=0.14)`. `apply_rgba` uses `.enumerate()` on `par_chunks_mut` for row-index access. |

---

### velocut-media

All FFmpeg work runs here on background threads. No egui dependency.

| File | Purpose |
|------|---------|
| `worker.rs` | `MediaWorker` — public API for `velocut-ui`. Owns: probe semaphore (max 4 concurrent), dedicated playback decode thread, dedicated scrub result channel `scrub_rx` (capacity 8, bypasses shared channel for low-latency delivery), per-job `Arc<AtomicBool>` cancellation map, `hq_sem` (cap 2 concurrent HQ/transition decode threads to prevent ~16 MB/thread RSS inflation under rapid L3 updates). Playback channel: six frames at preview-res (`bounded(6)`, ~3 MB total, down from 32-frame / 38+ MB). `Start`/`StartBlend` commands carry `preview_size: Option<(u32, u32)>` for canvas-matched decode output. `StartBlend` with `invert_ab=true` recycles the old primary decoder as `decoder_b` instead of opening a new file. **Coast mode**: entered when primary EOF fires during an outgoing blend; sends held/animated blend frames at ~30 fps instead of blocking on `recv()` so the UI stays fed while `clip_changed` fires. `coast_last_alpha` corrects the incoming `alpha_start` when coasting-into-StartBlend to prevent a visible jump, and `incoming_alpha_start` floors the carried alpha at the nominal midpoint so an outgoing half that EOF'd early cannot start the incoming half behind the playhead. Bridge loop uses `coast_last_primary` to generate real animated frames before the new primary burn. `crop_rgba()` helper for software center-crop before blend. Key methods: `request_frame` (overwrites scrub slot, aspect > 0 = 320px), `request_frame_hq(id, path, ts)` (one-shot HQ frame → `scrub_rx`, used by L3), `request_transition_frame(TransitionScrubRequest)` (decodes both clips at 320px, blends, sends to `scrub_rx`), `start_playback`, `start_blend_playback`, `stop_playback` (sends Stop then drains `pb_rx`). Encode thread launched at `THREAD_PRIORITY_BELOW_NORMAL` (Windows) / `nice(10)` (Linux/macOS). |
| `worker/pb_thread.rs` | The playback decode thread: primary frame loop, `ActiveBlend` state machine, coast/bridge frames, prebuffer burn, and the six-buffer frame pool. Detailed below. |
| `worker/blend.rs` | RGBA blend and crop utilities for the worker — `blend_rgba_transition`, `blend_rgba_transition_into`, `decode_transition_scrub_frame`, `crop_rgba`, `rotate_blended_frame`. No FFmpeg types cross this boundary. |
| `worker/types.rs`, `worker/semaphore.rs` | Frame-request and playback-command types, plus the generic counting-semaphore guard that caps concurrent probe and HQ decode threads. |
| `helpers/resample.rs` | `ensure_layout()` and the shared `SwsContext` resampling to 44.1 kHz stereo used by the clip and transition audio paths. |
| `helpers/log.rs` | `media_log!` routed to `%TEMP%\velocut.log` — the media-side twin of the UI helper. |
| `encode/` | Multi-clip H.264/MP4 pipeline, split by stage — `mod.rs` (clip loop, transition stitching, header/mux), `clip.rs` (clip decode/encode, transition blend and crossfade audio), `audio.rs` (AAC FIFO, fades, overlay mixing), `hw.rs` (hardware encoder selection). Hardware encoder selection in priority order: AMF (D3D11, Windows) → NVENC (CUDA) → VAAPI (Linux) → VideoToolbox (macOS) → libx264 (SW fallback). Each HW path builds an `AVHWFramesContext` and uploads YUV420P software frames via `av_hwframe_transfer_data`. `HwDeviceContext` RAII wrapper keeps the device context alive for the encoder's lifetime. `probe_hw_encode_capabilities()` runs a lightweight dry-run at startup and returns `HwEncodeCapabilities { sw_only, backend_name }` — used by the export UI to annotate resolution options. SW encoder uses `preset=medium` (more CPU-efficient per thread than "fast") and caps threads at half the logical CPU count so the system stays responsive during 2K/4K CPU encodes. Encode thread lowered to `THREAD_PRIORITY_BELOW_NORMAL` (Windows) / `nice(10)` (Linux/macOS) so UI, audio, and scrub-decode threads are never starved. `AudioOverlay` struct and `decode_overlay()` decode standalone A-row audio into `DecodedOverlay { left, right, start_sample, sample_count }`; overlays are mixed sample-accurate into `AudioEncState.fifo` via pointer-arithmetic path to avoid UB. If an overlay extends past the last video clip, the encoder appends black (Y=16) video frames to preserve the audio. `AudioFifo` carries `push_scaled_from()` for pre-roll sample trimming. Per-clip audio fade envelope (`fade_in_secs`, `fade_in_start_secs`, `fade_out_secs`, `fade_out_end_secs`) applied via `fade_gain()` (equal-power sqrt ramp with silence anchor support) at both the clip encode path and overlay decode path. `flush_audio_resampler()` performs a null-frame SwrContext flush after decoder EOF to extract the internally-buffered partial block — primary fix for 1080p audio dropout at clip boundaries. Non-monotonic DTS guarded in the transition packet write path. `CropScaler` center-crops source to output AR before scaling (no intermediate buffer). Monotonic PTS reassignment across clip boundaries. `ClipSpec.timeline_start` gives every clip its absolute position: the encoder emits black (Y=16) frames and matching FIFO silence for a leading or inter-clip gap, so the export keeps the timeline's length and keeps absolute-time audio overlays aligned. A keyed transition is exported only when the next clip is on the same V lane and butt-joined (`timeline_start == clip_end`, within `ADJACENCY_EPS`) — the same boundary rule the preview uses, so a gap or lane switch is a hard cut in both. At every clip boundary the AAC FIFO is aligned to the global video position (`out_frame_idx × 44100 / fps`): a shortfall (skip_audio, a video-only source, or an audio track that ends early) is padded with silence and overshoot is trimmed, so later clip audio and absolute-time overlays cannot drift earlier than the picture. Standalone A-row overlays are mixed at their absolute timeline position; an extracted-audio partner whose window was nudged or trimmed off its V anchor goes through the same overlay path with the V clip silenced (`build_encode_plan`). Mask-less PCM channel layouts are normalized by `helpers::resample::ensure_layout` before swresample, so a basic WAV overlay/source cannot panic the export. Mix levels match the preview's equal-power rule: the primary clip and each active overlay are scaled by `1/sqrt(N)` (N = one primary + active overlays), so adding music under a clip changes exported loudness exactly as it changes playback instead of leaving the primary 3 dB hot. Transition overlap frames now inherit per-clip filters: `tail_spec` carries the outgoing clip's `FilterParams`, `head_spec` carries the incoming clip's `FilterParams`. `decode_clip_frames()` calls `apply_filter_to_yuv_frame()` after scaling so blended transition frames reflect both clips' color grades. Transition audio is an equal-power crossfade across the whole zone (`equal_power_gains`) with `blend_indices` advancing both clips' material frame-for-frame, so a rendered transition sounds and moves like the preview instead of swapping at the cut. Transition dispatch via `registry()` built once before clip loop. Audio gated per-clip via `skip_audio`. `EncodeSpec` includes `audio_overlays: Vec<AudioOverlay>`. Sends `EncodeProgress` every 15 frames. |
| `decode.rs` | `LiveDecoder` — stateful per-clip decoder. `open(path, ts, aspect, cached_scaler, forced_size)` — 5 args. `cached_scaler` reused when source fmt+dims match (avoids SwsContext lookup-table re-init on backward scrub). `forced_size` is highest-priority size override (decoder_b size matching for mixed-resolution timelines). `aspect > 0` → 320px scrub; `aspect <= 0` → native resolution. `hw_device_ctx: Option<HwDeviceCtx>` — D3D11VA RAII wrapper (`av_buffer_unref` on drop), enabled only for HQ/playback decoders. `get_format_d3d11va` callback selects `AV_PIX_FMT_D3D11` (d3d11va2, auto hw_frames_ctx) first; falls back to `AV_PIX_FMT_D3D11VA_VLD` (older API, manual `allocate_d3d11va_vld_frames_ctx` with pool=4) then CPU. `decode_into_cpu_frame(src, dst)` materialises a decoded frame in a reusable `AVFrame` slot: `av_frame_move_ref` for software frames (no copy, no allocation), `av_hwframe_transfer_data` for GPU surfaces; detects hardware frames via `hw_frames_ctx != NULL` (more robust than pixel format integer comparison). `center_crop_and_scale()` handles NV12, YUV420P/J, and P010LE (10-bit H.264 Hi10P/HEVC Main10) in the playback path via pointer-arithmetic crop before swscale. Non-video streams discarded via `AVDiscard::AVDISCARD_ALL` at open time (prevents audio packet buffering with 5 concurrent decoders). `skip_until_pts` field: decode-only GOP burn (~4× faster than advance_to). `next_frame_into(&mut Vec<u8>)` decodes straight into a caller-owned buffer (playback passes one recycled from the UI, so the steady state allocates nothing); `next_frame()` is the allocating wrapper for one-shot callers. The decoder keeps three reusable AVFrames for its lifetime — `dec_frame` (receive target), `cpu_frame` (moved/transferred frame) and `scale_frame` (stretch-scaler output, buffer retained) — so the decode loops allocate no AVFrame per frame. `seek_demuxer(ictx, secs)` is the demuxer seek every decode path uses: it converts seconds to `AV_TIME_BASE` microseconds and seeks with `stream_index = -1`, the units and index `avformat_seek_file` expects — passing seconds made every seek a no-op and the open+burn paid the full file. `decode_one_frame_rgba(path, ts, aspect)` — one-shot RGBA decode for scrub transition blend; also uses lazy scaler and stream discard; `last_good` uses move semantics (one allocation on the happy path). |
| `probe.rs` | Duration, video dimensions, thumbnail (scaled to 160px wide at 10% seek). Single `ictx` — codec parameters copied via `Context::from_parameters` before seeking, eliminating the second file open. Non-video streams discarded via `AVDiscard::AVDISCARD_ALL` to prevent audio packet buffering during probe. SwsContext built lazily on the first decoded frame (avoids `AV_PIX_FMT_NONE` and coded-vs-display dimension issues). Runs under the probe semaphore. |
| `waveform.rs` | In-process audio decode via `ffmpeg-the-third`. Handles all common sample formats (f32, i16, i32, f64, u8 packed/planar). Downsamples to 4000-column peak array. |
| `audio.rs` | In-process audio decode + resample to 44100 Hz stereo f32le → temp WAV for rodio. No CLI subprocess or PATH dependency. Supports `source_offset` + `duration` trimming and pre-roll sample trimming for correct start alignment after keyframe-aligned seek. Streams samples to a per-request staging file (`velocut_audio_<id>_<gen>.staging` — generation distinguishes concurrent extractions of one library id) and renames it atomically over `velocut_audio_<id>.wav` on success; a failed extraction deletes its staging file, so readers never see a half-written WAV. Fixes WAV RIFF/data chunk size fields after write. `cleanup_audio_temp(path)` deletes both final `velocut_audio_<uuid>.wav` files and leftover `velocut_audio_<uuid>_<gen>.staging` staging files from the OS temp dir. |
| `helpers/seek.rs` | `seek_to_secs` with Windows EPERM soft-fail guard (skips if `ts <= 0.0`). Uses backward seek (`..=seek_ts`) — a forward seek on a mid-GOP offset would skip frames and cause a visible freeze; backward seek + PTS filter is the correct approach. **All seek sites must go through here** — bypassing causes wrong-position frames on Windows with certain containers at offset 0. |
| `helpers/yuv.rs` | Stride-aware YUV420P `extract_yuv` and `write_yuv`. All encode and crossfade paths go through these — direct plane indexing produces corrupted output when FFmpeg adds row padding. Blending is delegated to `VideoTransition::apply()`. |

#### Playback Blend Pipeline (`worker/pb_thread.rs`)

`ActiveBlend` struct holds the `PlaybackTransitionSpec` and a lazy `decoder_b: Option<LiveDecoder>`. For outgoing blends (`invert_ab=false`), decoder_b is pre-opened immediately on `StartBlend`. For incoming blends (`invert_ab=true`), the old primary decoder is **recycled** as decoder_b (already at the correct position) instead of opening a second file. During the decoder_b skip_until_pts burn window, `held_blend` (the last successfully blended frame) is sent as a frozen frame — preventing the transition from flashing away per 60-packet skip chunk. **Coast mode**: when primary EOF fires during an outgoing blend, the pb thread enters coast mode and continues sending animated blend frames at ~30 fps (using `coast_last_primary` + live decoder_b) rather than blocking on `recv()`. `coast_last_alpha` captures the exact alpha at EOF so the incoming `StartBlend` spec can correct `alpha_start` and avoid a visible effect-size jump at the handoff. `held_blend` cleared on Start/Stop/primary-EOF/StartBlend(invert_ab=false); preserved on StartBlend(invert_ab=true). `invert_ab` swaps the a/b args to `blend_rgba_transition` so clip_a is always "a" regardless of which clip is the primary decoder.

---

### velocut-ui

The egui application and binary entry point (~13K lines, 4-panel layout).

| File | Purpose |
|------|---------|
| `main.rs` | FFmpeg init, frameless window config, font setup, eframe run. `fix_taskbar_icon()` (Windows-only) patches `WS_EX_APPWINDOW` and propagates the class HICON to the window instance so borderless (`WS_POPUP`) windows appear correctly in the taskbar and alt-tab switcher. |
| `app.rs` | `VeloCutApp`: concrete typed module fields, full command dispatch in `process_command()`, undo/redo stacks (50 entries, `VecDeque`), encode orchestration, media polling. `restore_snapshot()` re-queues probes for any library clip with empty `waveform_peaks` after undo. `ClearProject` 8-step teardown order is load-bearing. |
| `context.rs` | `AppContext`: runtime-only handles (worker, caches, audio sinks). `ingest_media_results()` drains `scrub_rx` first (high-priority), then the shared result channel. Frame bucket cache capped at 192 MB; evicts the 32 furthest entries from playhead using O(N) partial select. `clear_all()` drops all 4 caches and resets the byte counter. |
| `theme.rs` | Color constants and egui style configuration. |
| `helpers/clip_query.rs` | Canonical lookup helpers: `timeline_clip`, `library_entry_for`, `video_clip_at_time` (playhead lookup resolved through `video_segments`, so it never matches an extracted A-row audio clip and always names the clip whose picture is on screen), `video_segments` (the non-overlapping video pieces that the preview, playback and `build_encode_plan` all read: V2 covers V1 for its own span and the covered clip is cut around the cover with its source mapping preserved), `has_live_partner` (a V↔A link whose partner still exists — an orphaned link is treated as a standalone clip), `selected_timeline_clip`, `is_extracted_audio_clip`, `linked_audio_clip`, `active_audio_clip` (extracted A-row priority over V-row; V-row clips with `audio_muted` skipped), `active_overlay_clips` (standalone A-row clips without `linked_clip_id`, play additively), `active_transition_at` (returns `TransitionZone` centered on cut at `[clip_a_end−D/2, clip_a_end+D/2)`, duration clamped via `TransitionType::clamped_secs` so the zone always fits inside the two adjacent clips; each clip's `*_source_ts` is its natural position at the playhead — `out_point + (t − cut)` and `in_point + (t − cut)` — so both pictures keep moving through the zone instead of one freezing), `transition_boundary` (the clip pair a keyed transition blends across — used by SetTransition to clamp durations), `playhead_source_timestamp`. `ADJACENCY_EPS` (1e-6) is the shared cut-adjacency tolerance — playback blend builders must use it too so preview and playback agree on where a transition exists. Uses `match...continue` (not `?`) in pair loops — `?` would abort search on the first clip pair without a transition, breaking 3+ clip timelines. |
| `helpers/format.rs` | UI-layer string utilities: `truncate(s, max)` (byte-count truncation to valid UTF-8 boundary) and `fit_label(text, max_px)` (pixel-budget truncation with ellipsis, used for timeline clip labels). |
| `helpers/log.rs` | `vlog(msg)` writes to `%TEMP%\velocut.log` via a persistent `OnceLock<Mutex<File>>` (opened once for the process lifetime to avoid per-call syscall overhead on high-frequency paths). `velocut_log!(...)` macro for format-string convenience. In release builds with `windows_subsystem = "windows"`, there is no console — all logging routes here. |
| `helpers/memory_manager.rs` | `MemoryManager` — proactive two-stage idle memory manager. Stage 1 (2s scrub idle): evicts `frame_bucket_cache` entries outside ±5s of the playhead. Stage 2 (30s deep idle): flushes all `frame_cache`, `frame_bucket_cache`, `scrub_textures`, `pb_textures`, calls `ctx.forget_all_images()`, and resets `egui::Memory` (preserving `options`). Thumbnail cache is capped at 100 entries (oldest-first eviction) but never flushed — thumbnails are small and expensive to re-probe. Encode in progress suppresses Stage 2; encode finishing resets the idle clock. |
| `helpers/reset.rs` | Ordered 8-step project teardown logic, extracted from `app.rs`. Ensures teardown sequence is consistent across `ClearProject` command and any other reset paths. |
| `modules/library.rs` | Thumbnail card grid with multi-select, drag-to-timeline, right-click context menu, batch import. Manual row chunking (`chunks(cols)` + `ui.horizontal()`) — required for correct wrapping inside `ScrollArea`. |
| `modules/preview_module.rs` | Live frame display with thumbnail fallback. `crop_uv_rect(tex_w, tex_h, target_ar)` handles mixed-AR clips via GPU-side center-crop — returns `(0,0)→(1,1)` when ARs match (zero overhead). Transport bar and volume slider via raw coordinate math. **Never use project AR to size decoder output** — source native AR always; `crop_uv_rect` is the correct layer. |
| `modules/timeline.rs` | Scrollable ruler + 4-lane track view. Clip blocks with thumbnail strips and waveform overlays. **Cross-track drag**: clips can be moved between tracks by dragging vertically — target row is computed from pointer Y each frame, enforced by `render_type` (video→even rows, audio→odd rows). A blue lane highlight shows the landing row one frame ahead. Edge-snapping uses neighbors in the target row, not the original. Floating `egui::Area` popups for transitions (5-column `egui::Grid` layout), per-clip volume/fade (three-column panel: Fade In \[ramp+delay\] \| Volume \| Fade Out \[ramp+tail\]), and color filter. Ruler/playhead snap targets use `start_time + duration − (1/30)` so the snap lands on the last valid frame rather than one frame past the clip end. Hotkeys: Space, Delete, S (split), ←/→ (frame step), Ctrl+Z/Y (undo/redo). |
| `modules/export_module.rs` | Resolution/fps/aspect controls, live encode progress, two-stage ⊘ Reset (5s countdown), auto-dismissing done/error banners. |
| `modules/audio_module.rs` | Rodio sink manager. Evicts sinks whose clip was removed (handles undo/redo during active playback) and rebuilds sinks whose clip **shape** changed: each active sink is stamped with its clip's `(source_offset, duration)` at sink-build time, and the tick compares stamps so sliding-window edits (drag/split/fade-anchor moves that change a clip's source mapping or length) get a fresh sink with the right decoder position without touching unchanged clips.Overlays use the same stamp check. Failed sink opens (missing WAV, decoder error) are cached per clip as an *episode*: the tick skips the reopen until `OPEN_RETRY` (2 s) elapses, so a permanently broken WAV leaves the clip silent and logs once instead of rebuilding and re-logging every frame; success, eviction, a WAV re-extraction or stop/seek ends the episode so the next failure is reported again. |
| `modules/video_module.rs` | Playback pipeline and 4-tier scrub system. `tick(state, ctx, egui_ctx)` — 3 args, `egui_ctx` required for `request_repaint_after`. On `just_started` or `clip_changed`, calls `build_incoming_blend_spec` first, then `.or_else(|| build_blend_spec)` — order is critical; `build_blend_spec` has no time guard and must be the fallback. Uses `start_blend_playback` if either returns `Some`, else `start_playback`. Both blend builders match clips on the SAME video row only (never `track_row % 2 == 0` — that paired V1 with V2), use `ADJACENCY_EPS` for adjacency and `clamped_secs` for the transition duration, matching the preview zone math exactly. L3 `request_repaint_after` is in the `else` (idle) branch and self-reschedules each tick — not a one-shot. |

---

## Key Dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| `eframe` / `egui` | 0.34 | UI framework |
| `ffmpeg-the-third` | forked | FFmpeg bindings (static) |
| `crossbeam-channel` | 0.5 | Worker thread channels |
| `rayon` | 1.12 | Parallel row processing in transition `apply_rgba` |
| `rodio` | 0.22 | Audio playback |
| `rfd` | 0.17 | Native file dialogs |
| `serde` | 1.0 | Project serialization |
| `uuid` | 1.23 | Clip identity |
| `png`               | 0.18 | Icon loading, frame export |
| `parking_lot`        | 0.12 | Fast primitives |

### FFmpeg Fork

VeloCut uses a custom fork of `ffmpeg-the-third` at [`eric-lautanen/velocut-ffmpeg-the-third`](https://github.com/eric-lautanen/velocut-ffmpeg-the-third) (branch `master`). The fork exposes low-level encoder/decoder flush control and pre-open hwaccel attachment that upstream does not provide. This is a long-term owned dependency — do not replace it with upstream.

The static FFmpeg build includes D3D11VA compiled in (`--enable-d3d11va`, `--enable-hwaccel=h264_d3d11va,...`). `d3d11.dll` and `dxgi.dll` are Windows system DLLs linked against MinGW import libs — no bundling required.

---

## Building

### Prerequisites

- Rust 1.87+ (the workspace's `rust-version`)
- MSYS2 / MINGW64 (Windows)
- The forked FFmpeg static libraries (linked via the `ffmpeg-the-third` fork — see its README for build instructions)

### Build

```bash
cargo build --release
```

The release binary is at `target/release/velocut.exe`.

---

## Architecture Notes

**Command flow:** UI modules receive `&ProjectState` (read-only) and emit `EditorCommand` values into a `pending_cmds` vec. After each frame, `app.rs::process_command()` dispatches all commands and mutates state. Modules never mutate state directly.

**Frame pipeline (per tick, in order):**
1. `poll_media()` → `poll_playback()` — frame cache writes, clip-transition eviction
2. `update()` — preview reads frame cache, panels render
3. `tick()` — scrub tier decisions, memory manager, additional cache evictions

Clip-transition eviction runs at the very top of `poll_playback()`, before `frame_cache` is read by preview.

**Scrub tiers:**
| Tier | Trigger | Resolution | Latency |
|------|---------|------------|---------|
| L1 | Nearest cached bucket frame | ≤640px stored | 0 ms |
| L2 | Exact-timestamp decode, every drag pixel | 320px | ~decode time |
| L2b | Coarse 2s prefetch window | 320px | Background |
| L3 | Precise frame after 150ms idle debounce | Native resolution | ~decode time |

L3 fires via `request_frame_hq` → `decode_frame(aspect=0.0)` → result delivered on `scrub_rx`. Does not check `frame_cache` or `frame_bucket_cache` before firing (those checks permanently blocked L3 in earlier builds).

**Playback clock:** `stable_dt` is the master clock — `current_time += stable_dt` every frame. PTS from decoded frames is used only for frame promotion gating, never for advancing time.

**Transition zone:** Centered on the cut at `[clip_a_end − D/2, clip_a_end + D/2)`. Inside it **both clips play at their natural timeline positions**: clip_a runs from D/2 before its out-point to D/2 *past* it (post-roll), clip_b from D/2 before its in-point (pre-roll) to D/2 past it, and alpha ramps 0→1 across the whole zone. That is what keeps both pictures moving — the earlier model took only D/2 of material per side, so one picture had to stand still for half the zone, which juddered in a render and rewound clip_a by D/2 at the seam in playback. Handle material (the D/2 a clip holds but does not show on the timeline) is what makes it possible; a source with none on one side — clip_b starting at frame 0, clip_a ending at the end of its file — holds that side's first/last frame for the part it cannot cover, and the render does exactly the same (`encode::clip::blend_indices`), so preview and export agree. The clip_a half starts a blend playback with `alpha_start=0.0, invert_ab=false` and its secondary decoder opens on clip_b at `in-point − D/2`. When the playhead crosses into clip_b's range, `build_incoming_blend_spec` fires (guarded by `elapsed >= half_d + TWO_FRAMES` where `TWO_FRAMES = 2/30s`) with `alpha_start=0.5 (flat), invert_ab=true`; its secondary decoder opens on clip_a at `out-point + elapsed` — the cut and onward into post-roll — so clip_a does not jump backwards at the seam. `alpha_start` is exactly `0.5` in the spec — making it dynamic (`0.5 + elapsed/D`) double-counts the elapsed offset already baked into `local_t` and causes a visible effect-size pop at the handoff. The pb thread then continues from the alpha of the frame that is actually on screen (`incoming_alpha_start`), floored at the nominal midpoint, so a handoff that lands a frame or two off the cut keeps the effect monotonic while an outgoing half that EOF'd early can no longer start the incoming half behind the playhead, where the rest of the fade would be truncated past the end of the zone. The incoming half's tail decoder is pre-opened and parked on the **cut** (`prepare_tail_decoder`), not the zone start, so the handoff reuses it with no open/burn stall and no positional jump. Coast mode advances alpha and `coast_ts` by measured wall-clock time between coast frames (`coast_frame_dt`) rather than a fixed 1/30 per frame: coast frames are drained at the display refresh rate, so a fixed step ran the effect at half speed on 60 Hz+ displays and let the coast timestamp drift behind the playhead.

**Audio fade envelope:** Equal-power sqrt ramp, computed by `fade_gain(pts_secs, source_offset, duration, fade_in_secs, fade_in_start_secs, fade_out_secs, fade_out_end_secs)`. Four parameters per clip: silence before ramp (`fade_in_start_secs`), ramp duration (`fade_in_secs`), ramp duration (`fade_out_secs`), silence after ramp (`fade_out_end_secs`). Applied at both playback (rodio, via per-sample gain in the audio module) and encode (per-decoded-frame scalar in the clip and overlay paths). Visualized on the timeline waveform as amber ramp lines and blue silence strips.

**Undo snapshots:** Full `ProjectState` clones, capped at 50 entries (`VecDeque`). Runtime-only fields (playback position, encode progress, pending queues) are preserved from live state after each undo/redo. Clips with empty `waveform_peaks` after a restore are automatically re-queued for probing.

**Hardware acceleration (decode):** D3D11VA initialized pre-open (`hw_device_ctx` + `get_format` callback set on `dec_ctx` before `decoder().video()?`). `get_format_d3d11va` prefers `AV_PIX_FMT_D3D11` (d3d11va2, auto hw_frames_ctx); falls back to `AV_PIX_FMT_D3D11VA_VLD` with manual `allocate_d3d11va_vld_frames_ctx` (pool=4), then CPU. `decode_into_cpu_frame` detects GPU frames via `hw_frames_ctx != NULL` and transfers via `av_hwframe_transfer_data`; software frames are moved into the same slot with `av_frame_move_ref`. P010LE (10-bit H.264 Hi10P / HEVC Main10) handled in `center_crop_and_scale` alongside NV12 and YUV420P. The scaler is rebuilt lazily on the first decoded frame when the format changes. All pixel-format comparisons use `ffi::AVPixelFormat` enum constants — never hardcoded integers.

**Hardware acceleration (encode):** `try_open_hw_encoder` tries AMF → NVENC → VAAPI → VideoToolbox → libx264 in order. Each HW path builds `AVHWFramesContext` (D3D11/CUDA/VAAPI surface pool, initial_pool_size=20) and uploads frames via `upload_frame_to_hw`. `HwDeviceContext` RAII wrapper keeps the raw `AVBufferRef*` alive for the encoder's lifetime. `probe_hw_encode_capabilities()` performs a device+frames-ctx dry-run at startup with no actual encode — completes in <100ms. SW fallback: `preset=medium`, `crf=18`, thread cap = `available_parallelism() / 2`.

**Memory management:** `MemoryManager::tick()` runs each frame from `tick_modules()`. Stage 1 fires after 2s of playhead stillness and trims `frame_bucket_cache` to ±5s around the playhead. Stage 2 fires after 30s of total inactivity and does a full flush including `scrub_textures`, `pb_textures` and `egui::Memory`. Both stages are re-armed on any playhead movement, play/pause toggle, library import, or encode activity change. Thumbnail cache is bounded at 100 entries independently.

**Blend performance:** The `apply_rgba` paths blend through a 16.16 fixed-point weight (`helpers::fixed_weight` / `blend_byte_fixed`) instead of `blend_byte`'s float multiply-add, with the weight hoisted out of the pixel loop — for the dissolve that is one weight per frame, for the geometric effects one per pixel. Parity with the float reference is asserted to ≤1 LSB in `helpers::fixed_blend_tests` and `crossfade::rgba_parity_tests`, so the optimisation cannot change what a dissolve looks like. Measured in-process against the pre-rewrite float/per-pixel-task code (`cargo test -p velocut-core --release -- --ignored --nocapture blend_speedup`), interleaved round by round at 1504×832: median speed-up 2.4–2.8× across runs (15.6 ms → 6.1 ms on a quiet machine, 38 ms → 16 ms with compiles running elsewhere). Individual rounds spread from 1.3× to 6.2×, because both versions are rayon-bound and the thread pool is shared — quote the median ratio, never a single round, and never the milliseconds without the load context.

Current cost of one `apply_rgba`, per frame (`... --ignored --nocapture blend_cost`, one run on a loaded machine): 1504×832 × Crossfade/Iris/ClockWipe ≈ 4.6 / 11.9 / 14.9 ms; 1080p ≈ 5.9 / 14.7 / 24.2; 1440p ≈ 10.9 / 12.9 / 26.6; 4K ≈ 15.0 / 19.7 / 63.5. The dissolve now fits a 60 fps frame at preview size; ClockWipe and Iris do not, and 4K is out of reach for all three — the wgpu case stands for them, not for the dissolve.

Where the remaining time goes matters more than the totals (`... blend_is_bandwidth`). At 1504×832 the blend maths on one thread is ~0.5 ms and a `memcpy` of the frame is 0.12 ms — the arithmetic was never the bottleneck. What costs is allocating the output: a fresh 5 MB `Vec` per frame is served by `mmap` and returned to the OS on drop, so writing the blend faults in ~1230 zero pages every frame.

**Frame-buffer reuse:** effects now implement `apply_rgba_into`, which blends into a caller-owned buffer; `apply_rgba` is a thin wrapper that allocates and calls it, so the two cannot drift and the `buffer_reuse_tests` pin every registered effect to the same bytes on both paths. Playback keeps one scratch buffer across frames and rotates it against `held_blend` (`blend::rotate_blended_frame`) so the blend always writes into already-faulted pages; the only remaining allocation per blended frame is the copy the channel takes ownership of. Measured with the process page-fault counter (`... --ignored --nocapture --test-threads=1 reuse_removes`, best of three rounds): the playback loop drops from **2451 to 1225 page faults per frame** at 1504×832 — exactly halved, and reproducible run to run — for 0.9–3.0 ms/frame less wall time on this machine. Fault counts are the trustworthy half of that measurement; the timings move with load like everything else here.

The second half of that pass is gone too. `PlaybackFrame::data` is a `FrameBuf`, which carries an optional return path: the UI simply drops the frame and the buffer goes back to the playback thread's pool (`pb_thread::refill_pool`, capped at six), so the next copy writes into memory that is already mapped. No consumer has to remember anything, and frames discarded by the UI's staleness loops return their buffers the same way. Measured through a real channel with a consumer that sleeps 2 ms per frame to stand in for the texture upload (`... recycling_the_channel_copy_stops_it_faulting`): **1225 → 163 faults/frame**. The 163 are frames sent while the pool was still empty — that bench's producer sends flat out, so it is a pessimistic bound; in playback the producer is rate-limited to the display and returns arrive well inside a frame. Two caveats on all of these numbers: they were taken on a 16-core machine shared with concurrent compiles, so absolute values are inflated and only same-process comparisons are trustworthy; and effect orderings move between runs (`Iris` has measured both above and below `ClockWipe` at preview size), so treat the per-effect ranking as approximate and the ratio-vs-baseline as the durable result.

**Playback allocations:** a displayed frame used to allocate its pixels five times over — once for the decode, twice for the dissolve (fused now), once for the blend copy, and again on the UI thread. The steady state is now allocation-free on the media side:

| allocation | where | status |
|---|---|---|
| Decoded frame | `decode.rs` `next_frame` | `next_frame_into` writes into a buffer the playback thread passes in, normally one the UI returned. Measured at 1504×832: 8.46 → 7.06 ms/frame (1.4 ms per frame, best of three runs of 40 frames). |
| decoder_b frame | blend path | `decoder_b_buf`, reused across frames |
| Blend output | effect `apply_rgba_into` | `blend_out`, reused (see Blend performance) |
| Frame handed to the UI | `rotate_blended_frame` | copied into a buffer the UI returned (`FrameBuf`) |
| Held/burn repeat frames | `pb_thread` | copied into a pooled buffer |
| Coast last-primary, prebuffer hold | `pb_thread` | in-place `copy_from_slice` into the buffer already held |
| `clip_b_path` | per blended frame | ~60 bytes, left alone |
| AVFrame structs | `decode.rs` loops | one `av_frame_alloc`/`av_frame_free` pair per decoded frame (two per frame: the receive target and the CPU copy) plus one per packet in the burn loops. `LiveDecoder` now keeps three frames for its lifetime — `dec_frame`, `cpu_frame`, `scale_frame` — and `decode_into_cpu_frame` fills the CPU slot by move (`av_frame_move_ref`, no copy, no allocation) for software frames. Measured cost of the removed pairs: 0.305 µs/frame, i.e. 0.004% of a 7.5 ms frame — real, correctly removed, and not where the time is. |
| Stretch-scaler output | fallback scale path | `scale_frame` keeps its preview-sized RGBA buffer: `SwsContext::run` allocates only when the output frame is empty, so the fallback now writes into faulted pages. Only reached for sources the cached path does not handle (anything but NV12/YUV420P/YUVJ420P/P010LE — i.e. not the common case), and the buffer costs 5 MB per decoder while it lives. |

**Playback textures:** the per-frame `load_texture` is gone. `CacheContext::pb_textures` holds one `TextureHandle` per clip (capped at four), and `video_module::upload_playback_texture` uploads into it with `set()`; `frame_cache` gets a clone of that handle for the preview to draw. The handle is deliberately *not* taken from `frame_cache`: its entry for a clip is often a clone of a scrub or thumbnail texture, and `set()` writes through the shared Arc, so reusing that handle would rewrite the pixels `thumbnail_cache` and `frame_bucket_cache` still point at (`playback_never_writes_through_a_shared_texture` pins this). A dimension change falls back to a fresh allocation, as on the scrub path.

Bounded by texture count rather than time, because a headless egui only queues deltas and never touches the GPU (`cargo test -p velocut-ui texture_reuse_tests`): **six displayed frames now allocate one texture where they used to allocate six**, and leave exactly one queued upload for it (a full `set` coalesces any pending delta for the same id) instead of six distinct textures with six names. What that removes per displayed frame is a GPU texture allocation, its driver-side free, a `String` name, and a `TextureManager` map entry. What it does not remove is the `ColorImage` the upload is built from — `set()` takes owned image data, so the preview-sized copy per frame stays.

**What is left, and why:**

- The `ColorImage` the texture upload is built from (above).
- The hardware-transfer destination buffer. `av_hwframe_transfer_data` documents that `dst` may be *clean*, in which case it allocates the destination with `av_frame_get_buffer`; it does not offer to write into a caller-supplied buffer, so on a D3D11VA machine every frame still pays one CPU-frame allocation (NV12 at 1504×832 ≈ 1.9 MB, zero-filled) inside FFmpeg. Nothing outside libavutil can hoist that out. It is also not exercised on the development machine at all: a probe that opens a decoder with the hwaccel path and looks for `hw_frames_ctx` on the decoded frames finds none, so every number on this page is software decode.
- Compressed packet buffers and their `AVPacket` wrappers: one per packet, allocated by `av_read_frame` and freed on drop. Reusing them means replacing the `packets()` iterator with a hand-written `av_read_frame`/`av_packet_unref` loop. `avcodec_send_packet` takes its own reference, so that would be safe — but the payload is copied by the demuxer either way, which leaves only the malloc, and it is not an AVFrame, so it has not been done.

**Adding a feature:**
1. Add `EditorCommand` variant in `velocut-core/src/commands.rs`
2. Create `modules/mymodule.rs` implementing `EditorModule`
3. Add `pub mod mymodule;` in `modules/mod.rs`
4. Add a concrete typed field in `VeloCutApp` (app.rs) and initialize in `new()`
5. Call `self.mymodule.ui(...)` in the appropriate panel in `update()`
6. Add a match arm in `process_command()`
7. If new `MediaResult` variants are needed: add to `media_types.rs`, handle in `context.rs::ingest_media_results()` only

**Adding a transition:**
1. Create `transitions/myname.rs`, implement `VideoTransition` (6 methods). `apply` outputs packed YUV420P. `apply_rgba` outputs packed RGBA using `par_chunks_mut` over rows — must be stateless across rows
2. Add ONE line to `declare_transitions!`: `myname::MyTransition => MyKind,`

All else is automatic: `TransitionKind` variant, registry, badge, popup, duration slider, encode path, scrub/playback blend.

---

## Known Future Work

- **wgpu GPU compute blend** *(high value, medium effort)*: replace `blend_rgba_transition` CPU path with a WGSL compute shader dispatched from the pb thread. eframe 0.34 already owns a wgpu `Device`+`Queue` — expose via `Arc` at `MediaWorker::new()`. Upload both NV12 frames as textures, NV12→RGBA+blend in one shader pass, output via `register_native_texture`. Touches: `worker.rs`, `media_types.rs` (`PlaybackFrame` gains texture-ID variant), `context.rs`, `video_module.rs`, `preview_module.rs`. Raw Vulkan (`ash`) is excessive — stay on wgpu. **Do not attempt until rayon interim is confirmed stable.**
- **Lower-res bucket frames**: store ≤640px (~1.2 MB vs ~8 MB/frame), fit ~160 frames in 192 MB. Needs downscale pass in scrub decode.
- **Velocity-scaled L2b prefetch**: scale 2s window to 8–10s on fast fling.
- **Hover prefetch / cursor frame preview**: `RequestScrubPrefetch(hover_time)` before drag.
- **Move `begin_render` to `export_module`**: blocked until `EditorModule::ui()` gains `&mut AppContext` or a command-callback.

---

## Acknowledgments

VeloCut was 99.9% coded by [Claude](https://claude.ai) (Sonnet 4.5 / 4.6) — Anthropic's AI assistant — in collaboration with Eric Lautanen. A genuine human-AI co-authorship from architecture through implementation. Emoji font hacks & font-family juggling by Grok (thanks, Ara). Because tofu blocks are unforgivable.

---

## License

MIT License

Copyright (c) 2026 Eric Lautanen

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.