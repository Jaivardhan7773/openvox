# Third-Party Notices

OpenVox is licensed under the **GNU General Public License v3.0 (GPL-3.0)** ([LICENSE](./LICENSE)) and makes use of the following permissively licensed libraries, models, and optional external drivers:

## Core Libraries
- **Tauri v2**, **React**, **TypeScript**, **Lucide Icons** — MIT / Apache-2.0
- **Signalsmith Stretch & Signalsmith Linear** (`src-tauri/cpp/`) — MIT License
- **cpal**, **ringbuf**, **symphonia**, **ort**, **ndarray**, **half**, **ureq**, **zip**, **windows-rs** — MIT / Apache-2.0 / MPL-2.0 (see `Cargo.toml`)

## On-Demand Neural AI Components (Downloaded Separately by the User)
- **Microsoft ONNX Runtime & DirectML** (`Microsoft.ML.OnnxRuntime.DirectML`, `Microsoft.AI.DirectML`) — MIT License / Microsoft redistributable license terms
- **ContentVec (`vec-768-layer-12.onnx`, `vec-256-layer-9.onnx`)** & **RMVPE (`rmvpe.onnx`)** — Open research model weights downloaded on demand from Hugging Face
- **Starter AI Personas (`woman_1.onnx`..`woman_3.onnx`, `rvc_full.onnx`)** — MIT-licensed models from [`ozada/onnx_rvc`](https://huggingface.co/ozada/onnx_rvc) and [`Cycl0/voice-changer-models`](https://huggingface.co/Cycl0/voice-changer-models)

## Optional Virtual Audio Driver
- **VB-CABLE Virtual Audio Device (`VB-Audio`)** — VB-CABLE is free/donationware proprietary software by **VB-Audio Software** (`https://vb-audio.com/Cable/`). OpenVox is not affiliated with VB-Audio; OpenVox’s built-in setup helper only fetches VB-Audio’s official unmodified driver pack when requested by the user and opens VB-Audio’s own installer with all VB-Audio branding and donationware licensing preserved. Consider supporting VB-Audio via their website if you rely on VB-CABLE.
