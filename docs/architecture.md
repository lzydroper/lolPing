# lolPing Rust Rewrite — Architecture & Spike Spec (v1)

**Branch:** `main` (Rust rewrite mainline; original Electron implementation is archived on `legacy-electron`)  
**Target Platform:** Windows 11 x64  
**Stack:** Rust + `gpui-kit` (`longbridge/gpui-kit` / `gpui`) + `windows` crate  

---

## 1. Product Scope & Non-Goals

### In Scope (v1)
1. **Unified Heterogeneous Wheel Engine + Nested Sub-wheels (二级轮盘)**
   - No rigid silos between "Ping Wheel", "Emote Wheel", and "Spray Wheel".
   - Any wheel can mix different slot action types: **Ping**, **Emote**, **Spray**, **Command** (e.g. Clear All Sprays, Mute), and **Sub-wheel** (二级轮盘).
   - Default presets still ship with ready-to-use classic layouts (Classic Ping Wheel, Emote Wheel, Spray Wheel, or Hybrid Wheel) powered by the exact same engine.
2. **High-Freedom Input & Hotkey Engine**
   - Supports arbitrary bindings across keyboard & mouse: **LMB / RMB / MMB / X1 / X2**, **Win (`LWin` / `RWin`)**, **Alt / Ctrl / Shift** (both generic and left/right-specific), **Caps Lock**, arbitrary virtual keys, and multi-key chords.
   - Decoupled activation styles: `KeyChord + MouseDrag`, `Pure MouseDrag`, `KeyHold + CursorMove`, `TapToggle`, and `InstantHotkey` / `Trigger + Click`.
   - Automatic cancel-key conflict avoidance (e.g. when RMB is the drag button, cancel defaults to LMB / `Esc`).
3. **Spray System (喷漆 — Valorant / CS2 Style)**
   - Leaves persistent or timed decals on screen at the target spot.
   - Multi-spray FIFO queue: configurable max count (`1..=20`, default `5`); exceeding the cap fades out the oldest spray.
   - Configurable lifetime (`5s..=300s` or `Permanent`), scale, opacity, spray-on animation & sound, plus one-key Clear All hotkey.
   - Supports PNG / WebP / animated GIF & WebP with alpha transparency.
4. **Apple macOS-Style Settings & Management UI (`gpui-kit`)**
   - Clean macOS System Settings aesthetic: frosted/translucent sidebar, high-whitespace grouped rounded cards, live hotkey recorder, visual drag-and-drop heterogeneous wheel & sub-wheel editor, spray/emote library manager.
   - Windows native tray icon, single-instance lock, optional launch-at-startup, fullscreen game auto-pause, and per-app exception list.

### Explicit Non-Goals (v1)
- **No AI Teammate** (removed completely: no screen scraping, UIA/COM context helper, MCP bridge, LLM clients, or PDF readers).
- **No Electron compatibility** (fresh Rust-native TOML configuration and clean internal models).
- **No Rooms in v1** (deferred to v2; `crates/core` exposes a clean domain event bus so v2 LAN/internet sync plugs in cleanly without refactoring the overlay or input engine).

---

## 2. Archived Reference Files

When cutting the Rust rewrite mainline, the following curated assets and references were retained on-branch:
- `assets/` — Extracted textures (41), sounds (22), emotes (132), and UI art (26).
- `build/icon.ico`, `build/icon.png` — Application icons.
- `tools/extract-assets/` — Reproducible League asset extraction scripts.
- `LICENSE` — MIT license.
- `docs/legacy/` — Curated Windows-critical references from the original codebase:
  - `docs/legacy/design.md` — Original design spec & Windows issue history (#66, #127, #139, #141, #142).
  - `docs/legacy/pings.ts` & `docs/legacy/emoteCatalog.ts` — Single source of truth for bundled asset IDs, filenames, sounds, and colorblind palettes.
  - `docs/legacy/decision.h` & `docs/legacy/hooks_win.cpp` — Original Win32 low-level hook & state machine edge cases.

Full original source history remains accessible on branch `legacy-electron`.

---

## 3. Core Domain Models

### 3.1 Unified Heterogeneous Wheel & Sub-Wheel Graph
```text
WheelDef {
    id: WheelId,
    name: String,
    size_px: f32,
    dead_zone_ratio: f32,       // default ~0.287 (86 / 300)
    slots: Vec<WheelSlot>,      // 4..=12 slices (default 8, N then clockwise)
    center_action: Option<SlotAction>,
}

WheelSlot {
    label: Option<String>,
    accent_color: Option<u32>,
    action: SlotAction,
}

enum SlotAction {
    Empty,
    Ping { ping_id: String },
    Emote { emote_ref: String },
    Spray { spray_id: String },
    Command(WheelCommand),      // ClearAllSprays | ToggleMute | ToggleEnabled
    SubWheel {
        wheel_id: WheelId,
        open_mode: SubWheelOpenMode, // HoverDwell(u32 ms) | OuterPush
    },
}
```
- **DAG Validation**: Config normalization rejects cycles (`A -> B -> A`) and caps nesting depth (default max depth = 2) to guarantee bounded UI state.
- **Anchor Semantics**: Opening a Level-2 sub-wheel preserves the **original Level-1 anchor point** (`origin_phys`) so releasing a Level-2 Ping/Emote/Spray lands accurately at the spot the user originally targeted, while the Level-2 wheel itself renders centered at the cursor (or sub-slot hub) for comfortable minimal hand travel.
- **Step-back / Cancel**: Moving into Level-2's center dead-zone or pressing Cancel either steps back to Level-1 or cancels the gesture cleanly.

### 3.2 High-Freedom Input State Machine (`crates/core`)
- Zero OS / zero UI dependencies; deterministic `(State, InputEvent) -> (State, Vec<Action>, Vec<Inject>)`.
- **Invariants (enforced by unit tests + `proptest`)**:
  1. Every swallowed mouse/key `Down` is paired with a swallowed `Up` or a paired async `Replay(Down, Up)` — no stuck keys/buttons under any event interleaving.
  2. `Alt` / `Win` modifiers that consumed a gesture emit `VK_NONAME` (`0xFC`) mask before key-up so Windows never activates menu bars or Start menu.
  3. Foreign chords (`Win+L`, `Win+D`, `Win+Shift+S`, `Alt+Tab`, `Ctrl+C/V`) immediately pass through without swallowing.
  4. Short clicks on RMB / MMB / X1 / X2 / custom keys replay in original order via an asynchronous queue outside the hook callback (never calling `SendInput` synchronously inside `WH_MOUSE_LL` / `WH_KEYBOARD_LL`).
  5. Watchdog cancels stuck gestures after 10s without mouse activity; OS key-state resync clears missed key-ups (UAC / Lock screen).

### 3.3 Spray Queue (`crates/core`)
- Tracks active sprays per display (physical & logical coordinates):
  - `id`, `asset_ref`, `display_id`, `x`, `y`, `scale`, `opacity`, `created_at`, `expires_at: Option<Instant>`.
  - Enforces `max_sprays: 1..=20` with FIFO eviction (triggering smooth fade-out of oldest entry).
  - Supports `clear_all()` via hotkey or tray menu.

---

## 4. Workspace Layout

```text
Cargo.toml
crates/
├── core/        # Pure Rust: bindings, input state machine, wheel/sub-wheel geometry, spray queue, catalog, TOML config
├── win-hook/    # Win32 WH_MOUSE_LL/WH_KEYBOARD_LL, live capture mode, async SendInput queue, IdleWatch parking, single-instance & startup
├── audio/       # Low-latency pre-decoded PCM sound bank (rodio WAV + pure-Rust Ogg Opus decoder, 8-voice atomic cap)
└── app/         # GPUI Kit Apple-style 5-tab settings UI, League/VALORANT wheel & aerosol FX, WebP/GIF anim engine, tray
```

---

## 5. Technical Spikes & Decision Log

Every architectural choice that an experiment can settle is prototyped before full production implementation.

### Spike A — GPUI Windows Transparent Click-Through Overlay & Spray Window Strategy
- **Goal**: Verify whether `gpui-kit` / `gpui` on Windows 11 supports true per-pixel alpha transparency + `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`, mixed-DPI placement, taskbar auto-hide safety (1-DIP inset), and OBS capture visibility.
- **Comparison**: Full-screen click-through overlay (idle-parked when empty) vs dedicated compact click-through spray windows when persistent sprays are present (to minimize interference with QQ/WeChat/Snipping Tool window auto-detection).
- **Observed Results (2026-12-30, Windows 11 1920x1080 @ 125% DPI)**:
  - **Toolchain & Backend**: `gpui-kit = "1.2.0"` default `gpui-pre` fails on Rust 1.99.1 due to `trim_prefix` in `gpui-pre-macros`; pinning `rust-toolchain.toml` to `1.101.0` and enabling `features = ["gpui-fast", "component", "assets"]` compiles and runs cleanly with `gpui-fast-windows` + `gpui-fast-d3d11`.
  - **Native Windows Capabilities Verified in `gpui-fast-windows`**: `WindowKind::PopUp` + `focus: false` + `WindowBackgroundAppearance::Transparent` already configures `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP`, `set_non_rude_hwnd` (taskbar auto-hide safe), `hide_dwm_border`, and `SW_SHOWNA`; `WindowBackgroundAppearance::Blurred` activates Windows 11 translucent blur for the macOS-style settings window.
  - **Verified `HWND` Styles**: `apply_overlay_window_styles` via `raw-window-handle` produced `GWL_EXSTYLE = 0x082801A8` (`WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_WINDOWEDGE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_TOPMOST`) with clean startup and shutdown.
  - **Recommendation**: Use `gpui-kit` (`gpui-fast`) uniformly for both settings/panels (`Blurred`) and overlay (`Transparent` + `PopUp` + `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`); for persistent sprays, keep the full-screen wheel overlay parked when no wheel/ping is active and optionally host long-lived sprays in compact click-through GPUI `PopUp` windows so screenshot tools' window detection never mistakes an empty full-screen overlay for a target window.

### Spike B — Win32 Low-Level Hook Threading Model & Free-Binding Invariants
- **Goal**: Measure `WH_MOUSE_LL` / `WH_KEYBOARD_LL` callback P99/Max latency under GPUI rendering load (in-process dedicated high-priority OS thread vs separate tiny helper process), and verify RMB drag + short-click context menu replay, `Win` key Start-menu suppression, and `proptest` invariants.
- **Observed Results (2026-12-30)**:
  - `lolping-core` passes all 9 deterministic + `proptest` invariant tests (including `Win + RMB drag` with auto LMB cancel & `VK_NONAME` mask, pure RMB short-click context-menu replay, Left/Right Win key distinction, `Win+D` foreign chord pass-through, nested Level-2 sub-wheel preserving Level-1 anchor, DAG cycle rejection, spray FIFO eviction, and random-sequence OS mouse-button balance invariant).
  - `lolping-win-hook` installs both `WH_MOUSE_LL` and `WH_KEYBOARD_LL` on a dedicated `THREAD_PRIORITY_HIGHEST` OS thread with async `PostThreadMessageW` `SendInput` queue and `QueryPerformanceCounter` live telemetry; cleanly hooks and unhooks on exit.
  - **Environment Pitfall Discovered (Windows Documents Folder)**: Running an `.exe` directly out of a redirected Windows `Documents` directory (`E:\系统\文档\...`) silently dropped cross-process `WH_MOUSE_LL` callbacks on this machine (`samples=0`), whereas running the **exact same binary** from `%LOCALAPPDATA%\Temp\...` or `E:\Code\...` delivered global hooks across all windows at **`avg = 9.6 µs | P99 = 23.6 µs | max = 45.0 µs`**! Project migrated to `E:\Code\Rust\lolping` so plain `cargo run -p lolping-app` works globally across all windows out of the box.
  - **Recommendation**: Start with the in-process dedicated high-priority OS hook thread (zero IPC overhead, clean Drop unhooking), while keeping `lolping-win-hook` isolated as its own crate so it can be moved into a tiny helper binary later only if real-world GPU driver stalls ever push callback P99 > 1 ms.

### Spike C — Low-Latency Audio & Idle Zero-Redraw Verification
- **Goal**: Measure trigger-to-audio latency (`rodio`/`cpal`/WASAPI), decode bundled Ogg Opus emote audio without C/FFI deps, and confirm GPUI idle CPU/GPU usage drops to ~0% with 250ms `IdleWatch` overlay parking.
- **Observed Results (2026-12-30)**:
  - `lolping-audio` decodes all **24 WAV** ping/spray/erase clips via `rodio 0.23` plus all **44 bundled Ogg Opus** League emote clips via a custom RFC 3533 Ogg page reader + pure-Rust `opus-decoder 0.1.1` (total **68** pre-decoded `Arc<[f32]>` clips, zero-copy `ClipSource`, `MAX_CONCURRENT_VOICES = 8`).
  - Note: `opus-decoder` and `image` are compiled with `opt-level = 3` (`overflow-checks = false` for `opus-decoder`) in `[profile.dev.package]` for fast startup decoding and smooth animated WebP/GIF playback.
  - `OverlayView` requests animation frames strictly on demand (`has_active_animations`) and parks idle overlays off-display after `250 ms` (`IDLE_PARK_MS`) keeping `1 px` on-monitor to preserve DPI while allowing QQ/WeChat/Snipping Tool window detection to pass through cleanly.
- **Status**: **Verified & Shipped in v1** (see `docs/roadmap.md` for v1.x release polish and v2 plans).
