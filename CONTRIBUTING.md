# Contributing to OpenVox

Thank you for helping keep **OpenVox** free, open-source, and completely free of paywalls.

## Ground Rules
1. **Clean-Room & Open Licenses Only:** Never commit, copy, or reverse-engineer proprietary weights, binaries, voice assets, or closed-source code from commercial voice changers. Every asset and neural model linked or bundled must have a permissive license compatible with this repository (e.g., MIT, Apache-2.0, BSD, CC0, or explicit redistribution terms noted in `THIRD_PARTY_NOTICES.md`).
2. **Audio Thread Discipline:** Audio callbacks in `src-tauri/src/audio/engine.rs` and `dsp.rs` must remain allocation-free and lock-free (`try_lock` / `ringbuf` SPSC queues). Heavy processing (ONNX inference, file decoding, HTTP downloads) belongs on worker threads.
3. **Never Leave Users Without a Mic:** Any modification to `src-tauri/src/audio/win_routing.rs` or `state.rs` must preserve clean restoration of `restore_default_mic_id` on stop, quit, and crash recovery.

## Local Checks Before Opening a Pull Request

```powershell
# Frontend type-check & production bundle
pnpm build

# Rust tests (DSP, Soundboard, AI math, COM routing)
cd src-tauri
cargo test
```

*(Note: `e2e_verify_rvc_directml_pipeline` is marked `#[ignore]` because it downloads ~500 MB of ONNX Runtime & base models from NuGet/HuggingFace; you can run it explicitly with `cargo test --release e2e_verify_rvc_directml_pipeline -- --ignored --nocapture`.)*
