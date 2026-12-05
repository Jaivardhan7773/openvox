# OpenVox Voice Changer

**OpenVox Voice Changer** is a 100% free, open-source (**GPL-3.0**) Voicemod alternative — a real-time Windows voice changer, local neural AI voice converter, and polyphonic soundboard built with **Rust** (`cpal`, `ringbuf`, `symphonia`, `ort`) + **C++** (`Signalsmith Stretch`) + **Tauri v2, React & TypeScript**.

No accounts, no cloud voice uploads, no locked voice slots, and no paywalls.

---

## Screenshots

![OpenVox Voicebox Studio](./docs/screenshots/voicebox-studio.jpg)

| Neural AI Voices (RVC ONNX) | Virtual Mic & Routing Setup |
| :---: | :---: |
| ![AI Voices](./docs/screenshots/ai-voices.jpg) | ![Virtual Mic Setup](./docs/screenshots/virtual-mic-setup.jpg) |

---

## Key Features

### Real-Time DSP Voice Engine (Zero-Click Lock-Free Audio)
- **Signalsmith Stretch Spectral Pitch & Formant Shifting** (`src-tauri/cpp/stretch_bridge.cpp`) with sub-octave bass harmonizer
- **Studio Chain:** Hysteresis noise gate, 85 Hz vocal HPF, studio EQ, dynamic vocal compressor, and output limiter
- **Character FX:** Ring modulator, metallic comb resonator, radio/megaphone bandpass filters, asymmetric overdrive, bitcrusher, stereo chorus, and Schroeder reverb
- **10 Built-In Presets + Custom Lab:** *Clean Studio*, *The Narrator*, *Gas Mask Comms*, *Deep Titan*, *Tiny Helium*, *Cyber Droid*, *Megaphone*, *Abyssal Demon*, *8-Bit Retro*, and *Space Comms* — plus custom presets & JSON import/export

### Local Neural AI Voice Conversion (RVC ONNX)
- **100% Local Processing:** Runs Speech-to-Speech **RVC v1/v2 `.onnx`** voice conversion on your own PC using **ONNX Runtime** (`DirectML GPU` or `Multi-Core CPU`) — zero cloud servers
- **On-Demand Runtime Setup:** Keeps `openvox.exe` compact by downloading Microsoft ONNX Runtime (`1.24.4`), DirectML (`1.15.4`), ContentVec (`vec-768-layer-12.onnx`), and optional `vec-256` / `RMVPE` models directly into `%APPDATA%\dev.openvox.desktop\ai`
- **Custom `.onnx` Importer + Open MIT Personas:** Drop in any RVC v1/v2 `.onnx` voice model (FP16 or FP32) or grab curated MIT-licensed starter personas (*Aria Studio*, *Lyra Bright*, *Nova Velvet*, *Kael Character*)
- **Real-Time SOLA Streaming:** Dedicated `openvox-ai-worker` thread communicating over lock-free SPSC ring buffers, pure-Rust YIN pitch tracking (or optional RMVPE), live pitch shifting (`-24..+24 st`), and SOLA overlap-add stitching

### Automatic Windows Routing & Soundboard
- **Auto-Set Windows Default Mic:** Uses Windows `IPolicyConfig` COM (`src-tauri/src/audio/win_routing.rs`) to switch Windows’ Default Microphone to your Virtual Mic when OpenVox turns on — and automatically restores your hardware microphone on Stop/Quit (with startup crash recovery)
- **In-App 1-Click Virtual Mic Setup:** Downloads & launches the **VB-Cable** driver installer cleanly without hunting through zip files
- **Polyphonic Soundboard:** Decodes `.wav`, `.mp3`, `.ogg`, and `.flac` clips via `symphonia`, ships a built-in starter pack, and provides independent **To Mic** and **To Headphones** volume sliders + overlap / cut-previous playback modes
- **Global Shortcuts & System Tray:** Bind system-wide hotkeys to any voice preset, soundboard clip, Mic Mute, Voice FX Bypass, or Stop All, with minimize-to-tray support
- **Customizable Studio UI:** *Obsidian Dark* (`#c8f53d` Acid Lime default), *Midnight Indigo*, *Crisp White*, and *Warm Paper* themes with custom accent color swatches

---

## Architecture Overview

```text
Mic (WASAPI/cpal) ──► ringbuf ──► DSP / Clean Pre-Gate
                                      │
          ┌─── DSP Mode ──────────────┴─── AI Mode (ringbuf ──► openvox-ai-worker)
          ▼                                    ContentVec + YIN/RMVPE + RVC ONNX + SOLA
   Processed Mic ◄─────────────────────────────┘
          │
          ├── + Soundboard Mixer ──► Virtual Mic Output (Discord / WhatsApp / OBS)
          └── + Hear Myself      ──► Headphone Monitor Output
```

---

## Virtual Microphone Setup (Discord, WhatsApp, OBS, Games)

1. Open **OpenVox** → click **Audio Devices** (top right) → click **1-Click Install Virtual Mic (VB-Cable)**.
2. Approve the Windows UAC prompt and click **Install Driver**, then click **Refresh & Detect** in OpenVox.
3. Make sure **Auto-Set Virtual Mic as Windows Default Mic** is enabled (on by default). Whenever you turn OpenVox **On**, apps using the Windows default mic (WhatsApp, Discord, Chrome, games) automatically receive your OpenVox voice, and your real mic is restored when you turn OpenVox **Off**.

> **Just testing on headphones?** Select your headphones under **Headphone Monitor Output**, press the **Power** button on the bottom dock, and click **Hear Myself**. *(On Bluetooth headsets, keep Input set to your laptop/USB mic so Bluetooth doesn’t switch into low-bandwidth HFP call mode.)*

---

## Building from Source (Windows 10/11)

### Prerequisites
- **Node.js** (18+) & **pnpm** (`npm i -g pnpm`)
- **Rust** (`rustup` — MSVC toolchain `x86_64-pc-windows-msvc`)
- **Visual Studio Build Tools** (Desktop development with C++ for compiling `stretch_bridge.cpp` via `cc`)
- **WebView2 Runtime** (pre-installed on Windows 10/11)

### Commands

```powershell
# Install JS dependencies
pnpm install

# Run Rust DSP, soundboard, routing & AI unit tests
cd src-tauri
cargo test
cd ..

# Launch in development mode
pnpm tauri dev

# Build standalone release executable (src-tauri/target/release/openvox.exe)
pnpm tauri build --no-bundle
```

---

## Contributing & Third-Party Notices

- Contributions are welcome — see [CONTRIBUTING.md](./CONTRIBUTING.md).
- Third-party libraries, models, and Virtual Cable notices are listed in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).

## License & Commercial Use

Copyright (C) 2026 Jaivardhan Singh Rathore.

OpenVox is free software licensed under the **GNU General Public License v3.0 (GPL-3.0)** — see [LICENSE](./LICENSE). Any modified or redistributed version of OpenVox must also remain open source under GPL-3.0.

- **Commercial Dual-Licensing:** If your company wishes to integrate or bundle OpenVox inside a closed-source/proprietary product without GPL-3.0 source disclosure obligations, contact the author via GitHub (`@Jaivardhan7773`) for a commercial license.
- **Support Development:** If OpenVox saved you from paying for a voice changer, you can [Buy Me a Coffee](https://buymeacoffee.com/jayvardhan).
