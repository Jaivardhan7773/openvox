mod ai_manager;
mod audio;
mod presets;
mod state;

use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use uuid::Uuid;

use crate::ai_manager::{
    build_voice_meta, download_base_model, download_starter_voice, install_runtime_and_base,
    AiRuntimeStatus, AiVoiceModelMeta,
};
use crate::audio::engine::{is_vb_cable_name, list_audio_devices};
use crate::audio::soundboard::decode_audio_file;
use crate::audio::{
    AudioDevicesList, DspParams, EngineStartRequest, EngineStatus, SoundboardClipMeta, VoicePreset,
};
use crate::state::{handle_shortcut_id, write_wav_mono, AppState, RecordingStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub status: EngineStatus,
    pub active_preset_id: String,
    pub params: DspParams,
    pub presets: Vec<VoicePreset>,
    pub clips: Vec<SoundboardClipMeta>,
    pub saved_input_device: Option<String>,
    pub saved_virtual_output_device: Option<String>,
    pub saved_monitor_output_device: Option<String>,
    pub allow_soundboard_overlap: bool,
    pub mute_hotkey: Option<String>,
    pub bypass_hotkey: Option<String>,
    pub stop_all_hotkey: Option<String>,
    pub theme_mode: String,
    pub theme_accent: String,
    pub compact_grid: bool,
    pub minimize_to_tray: bool,
    pub ai_status: AiRuntimeStatus,
    pub ai_voices: Vec<AiVoiceModelMeta>,
    pub active_ai_voice_id: Option<String>,
    pub ai_use_directml: bool,
    pub ai_pitch_shift: f32,
    pub ai_chunk_ms: u32,
    pub ai_use_rmvpe: bool,
    pub ai_wet_mix: f32,
}

fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

#[tauri::command]
async fn get_bootstrap(app: AppHandle) -> Result<BootstrapPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let status = state.get_status();
        let ai_status = state.get_ai_status();
        let cfg = state.config.read().clone();
        let params = *state.params.read();
        let presets = state.all_presets();
        Ok(BootstrapPayload {
            status,
            active_preset_id: cfg.active_preset_id,
            params,
            presets,
            clips: cfg.soundboard_clips,
            saved_input_device: cfg.input_device,
            saved_virtual_output_device: cfg.virtual_output_device,
            saved_monitor_output_device: cfg.monitor_output_device,
            allow_soundboard_overlap: cfg.allow_soundboard_overlap,
            mute_hotkey: cfg.mute_hotkey,
            bypass_hotkey: cfg.bypass_hotkey,
            stop_all_hotkey: cfg.stop_all_hotkey,
            theme_mode: cfg.theme_mode,
            theme_accent: cfg.theme_accent,
            compact_grid: cfg.compact_grid,
            minimize_to_tray: cfg.minimize_to_tray,
            ai_status,
            ai_voices: cfg.ai_voices,
            active_ai_voice_id: cfg.active_ai_voice_id,
            ai_use_directml: cfg.ai_use_directml,
            ai_pitch_shift: cfg.ai_pitch_shift,
            ai_chunk_ms: cfg.ai_chunk_ms,
            ai_use_rmvpe: cfg.ai_use_rmvpe,
            ai_wet_mix: cfg.ai_wet_mix,
        })
    })
    .await
    .map_err(|e| format!("Bootstrap task failed: {e}"))?
}

#[tauri::command]
async fn refresh_devices(app: AppHandle) -> Result<AudioDevicesList, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let list = list_audio_devices()?;
        let has_vb = list.outputs.iter().any(|o| is_vb_cable_name(&o.name));
        state
            .engine
            .metrics
            .vb_cable_detected
            .store(has_vb, Ordering::Relaxed);
        Ok(list)
    })
    .await
    .map_err(|e| format!("Device scan task failed: {e}"))?
}

#[tauri::command]
async fn start_engine(app: AppHandle, req: EngineStartRequest) -> Result<EngineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.start_engine(req)
    })
    .await
    .map_err(|e| format!("Engine start task failed: {e}"))?
}

#[tauri::command]
async fn stop_engine(app: AppHandle) -> Result<EngineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.stop_engine();
        Ok(state.get_status())
    })
    .await
    .map_err(|e| format!("Engine stop task failed: {e}"))?
}

#[tauri::command]
async fn install_vb_cable() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(crate::audio::win_routing::download_and_launch_vbcable_installer)
        .await
        .map_err(|e| format!("VB-Cable installer task failed: {e}"))?
}

#[tauri::command]
fn start_recording(state: State<AppState>) -> Result<RecordingStatus, String> {
    state.start_recording()
}

#[tauri::command]
fn stop_recording(state: State<AppState>) -> RecordingStatus {
    state.stop_recording()
}

#[tauri::command]
fn get_recording_status(state: State<AppState>) -> RecordingStatus {
    state.recording_status()
}

#[tauri::command]
fn clear_recording(state: State<AppState>) -> RecordingStatus {
    state.clear_recording()
}

#[tauri::command]
fn play_recording(state: State<AppState>) -> Result<(), String> {
    let samples = state.recorded_pcm.lock().clone();
    if samples.is_empty() {
        return Err("No voice recording captured yet.".to_string());
    }
    let _ = state
        .engine
        .send_soundboard_play(std::sync::Arc::new(samples), 1.0, false)?;
    Ok(())
}

#[tauri::command]
fn save_recording_wav(file_path: String, state: State<AppState>) -> Result<(), String> {
    let samples = state.recorded_pcm.lock().clone();
    if samples.is_empty() {
        return Err("No voice recording captured yet.".to_string());
    }
    let sr = *state.recorded_sr.lock();
    write_wav_mono(Path::new(&file_path), sr, &samples)
}

#[tauri::command]
fn add_recording_to_soundboard(
    app: AppHandle,
    clip_name: Option<String>,
    state: State<AppState>,
) -> Result<Vec<SoundboardClipMeta>, String> {
    let samples = state.recorded_pcm.lock().clone();
    if samples.is_empty() {
        return Err("No voice recording captured yet.".to_string());
    }
    let sr = *state.recorded_sr.lock();
    let rec_dir = state.ai_dirs.root.parent().unwrap_or(Path::new(".")).join("recordings");
    let _ = fs::create_dir_all(&rec_dir);
    let id = Uuid::new_v4().to_string();
    let wav_path = rec_dir.join(format!("rec-{id}.wav"));
    write_wav_mono(&wav_path, sr, &samples)?;

    let decoded = decode_audio_file(&wav_path, state.engine.metrics.sample_rate.load(Ordering::Relaxed).max(44100))?;
    let name = clip_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Voice Clip".to_string());
    let meta = SoundboardClipMeta {
        id: id.clone(),
        name,
        file_path: wav_path.to_string_lossy().to_string(),
        duration_ms: decoded.duration_ms,
        hotkey: None,
        volume_db: -1.0,
        color: "#c8f53d".to_string(),
        loaded: true,
        error: None,
    };
    state.decoded_clips.write().insert(id, decoded);
    state.config.write().soundboard_clips.push(meta);
    state.save_config();
    let clips = state.config.read().soundboard_clips.clone();
    let _ = app.emit("openvox-state-changed", "clip");
    Ok(clips)
}

#[tauri::command]
fn set_auto_switch_default_mic(enabled: bool, state: State<AppState>) -> EngineStatus {
    state.config.write().auto_switch_default_mic = enabled;
    let active_virtual = state
        .engine
        .active_info
        .read()
        .as_ref()
        .and_then(|i| i.virtual_output_device.clone());
    if state.engine.metrics.running.load(Ordering::Relaxed) {
        if enabled {
            state.apply_auto_default_mic(active_virtual.as_deref());
        } else {
            state.restore_default_mic();
        }
    }
    state.save_config();
    state.get_status()
}

#[tauri::command]
fn get_engine_status(state: State<AppState>) -> EngineStatus {
    state.get_status()
}

#[tauri::command]
fn update_dsp_params(
    app: AppHandle,
    params: DspParams,
    active_preset_id: Option<String>,
    state: State<AppState>,
) {
    *state.params.write() = params;
    if let Some(pid) = active_preset_id {
        let had_ai = state.config.read().active_ai_voice_id.is_some();
        {
            let mut cfg = state.config.write();
            cfg.active_preset_id = pid;
            cfg.active_ai_voice_id = None;
        }
        if had_ai {
            state.ai_worker.unload();
            let _ = app.emit("openvox-state-changed", "ai");
        }
    }
    state.save_config();
}

#[tauri::command]
fn set_theme_preferences(
    theme_mode: String,
    theme_accent: String,
    compact_grid: bool,
    minimize_to_tray: bool,
    state: State<AppState>,
) {
    {
        let mut cfg = state.config.write();
        cfg.theme_mode = theme_mode;
        cfg.theme_accent = theme_accent;
        cfg.compact_grid = compact_grid;
        cfg.minimize_to_tray = minimize_to_tray;
    }
    state.save_config();
}

#[tauri::command]
fn save_custom_preset(preset: VoicePreset, state: State<AppState>) -> Vec<VoicePreset> {
    {
        let mut cfg = state.config.write();
        if let Some(existing) = cfg.custom_presets.iter_mut().find(|p| p.id == preset.id) {
            *existing = VoicePreset {
                is_builtin: false,
                ..preset
            };
        } else {
            let mut new_preset = preset;
            if new_preset.id.is_empty() {
                new_preset.id = format!("custom-{}", Uuid::new_v4());
            }
            new_preset.is_builtin = false;
            cfg.custom_presets.push(new_preset);
        }
    }
    state.save_config();
    state.all_presets()
}

#[tauri::command]
fn delete_custom_preset(preset_id: String, state: State<AppState>) -> Vec<VoicePreset> {
    {
        let mut cfg = state.config.write();
        cfg.custom_presets.retain(|p| p.id != preset_id);
        if cfg.active_preset_id == preset_id {
            cfg.active_preset_id = "builtin-clean-studio".to_string();
        }
    }
    state.save_config();
    state.all_presets()
}

#[tauri::command]
fn set_preset_hotkey(
    app: AppHandle,
    preset_id: String,
    hotkey: Option<String>,
    state: State<AppState>,
) -> Result<(Vec<VoicePreset>, Vec<String>), String> {
    let clean_hk = hotkey
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    {
        let mut cfg = state.config.write();
        if let Some(p) = cfg.custom_presets.iter_mut().find(|p| p.id == preset_id) {
            p.hotkey = clean_hk;
        } else if let Some(hk) = clean_hk {
            cfg.builtin_hotkeys.insert(preset_id, hk);
        } else {
            cfg.builtin_hotkeys.remove(&preset_id);
        }
    }
    state.save_config();
    let warnings = state.sync_shortcuts(&app);
    Ok((state.all_presets(), warnings))
}

#[tauri::command]
async fn export_presets_json(app: AppHandle, file_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let custom = state.config.read().custom_presets.clone();
        let json = serde_json::to_string_pretty(&custom)
            .map_err(|e| format!("Failed serializing presets: {e}"))?;
        fs::write(file_path, json).map_err(|e| format!("Failed writing preset file: {e}"))
    })
    .await
    .map_err(|e| format!("Export task failed: {e}"))?
}

#[tauri::command]
async fn import_presets_json(
    app: AppHandle,
    file_path: String,
) -> Result<Vec<VoicePreset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let raw = fs::read_to_string(file_path).map_err(|e| format!("Failed reading file: {e}"))?;
        let imported: Vec<VoicePreset> =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid OpenVox preset JSON: {e}"))?;
        {
            let mut cfg = state.config.write();
            for mut p in imported {
                p.id = format!("custom-{}", Uuid::new_v4());
                p.is_builtin = false;
                p.hotkey = None;
                cfg.custom_presets.push(p);
            }
        }
        state.save_config();
        Ok(state.all_presets())
    })
    .await
    .map_err(|e| format!("Import task failed: {e}"))?
}

#[tauri::command]
async fn add_soundboard_clips(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<Vec<SoundboardClipMeta>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let target_sr = state
            .engine
            .metrics
            .sample_rate
            .load(Ordering::Relaxed)
            .max(44100);
        let palette = ["#c8f53d", "#00e5ff", "#f97316", "#a855f7", "#ec4899", "#eab308"];

        for path_str in paths {
            let p = Path::new(&path_str);
            let clip_id = Uuid::new_v4().to_string();
            let name = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Clip")
                .to_string();
            let idx = state.config.read().soundboard_clips.len();
            let color = palette[idx % palette.len()].to_string();

            match decode_audio_file(p, target_sr) {
                Ok(decoded) => {
                    let meta = SoundboardClipMeta {
                        id: clip_id.clone(),
                        name,
                        file_path: path_str,
                        duration_ms: decoded.duration_ms,
                        hotkey: None,
                        volume_db: -2.0,
                        color,
                        loaded: true,
                        error: None,
                    };
                    state.decoded_clips.write().insert(clip_id, decoded);
                    state.config.write().soundboard_clips.push(meta);
                }
                Err(err) => {
                    let meta = SoundboardClipMeta {
                        id: clip_id,
                        name,
                        file_path: path_str,
                        duration_ms: 0,
                        hotkey: None,
                        volume_db: -2.0,
                        color,
                        loaded: false,
                        error: Some(err),
                    };
                    state.config.write().soundboard_clips.push(meta);
                }
            }
        }

        state.save_config();
        let clips = state.config.read().soundboard_clips.clone();
        Ok(clips)
    })
    .await
    .map_err(|e| format!("Add clips task failed: {e}"))?
}

#[tauri::command]
fn update_soundboard_clip(
    app: AppHandle,
    clip: SoundboardClipMeta,
    state: State<AppState>,
) -> Result<(Vec<SoundboardClipMeta>, Vec<String>), String> {
    {
        let mut cfg = state.config.write();
        if let Some(existing) = cfg.soundboard_clips.iter_mut().find(|c| c.id == clip.id) {
            existing.name = clip.name;
            existing.volume_db = clip.volume_db;
            existing.color = clip.color;
            existing.hotkey = clip
                .hotkey
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
        }
    }
    state.save_config();
    let warnings = state.sync_shortcuts(&app);
    Ok((state.config.read().soundboard_clips.clone(), warnings))
}

#[tauri::command]
fn remove_soundboard_clip(
    app: AppHandle,
    clip_id: String,
    state: State<AppState>,
) -> Vec<SoundboardClipMeta> {
    state.stop_clip(&clip_id);
    state.decoded_clips.write().remove(&clip_id);
    state
        .config
        .write()
        .soundboard_clips
        .retain(|c| c.id != clip_id);
    state.save_config();
    let _ = state.sync_shortcuts(&app);
    state.config.read().soundboard_clips.clone()
}

#[tauri::command]
fn trigger_soundboard_clip(clip_id: String, state: State<AppState>) -> Result<EngineStatus, String> {
    state.trigger_clip(&clip_id)?;
    Ok(state.get_status())
}

#[tauri::command]
fn stop_soundboard_clip(clip_id: String, state: State<AppState>) -> EngineStatus {
    state.stop_clip(&clip_id);
    state.get_status()
}

#[tauri::command]
fn stop_all_soundboard_clips(state: State<AppState>) -> EngineStatus {
    state.stop_all_clips();
    state.get_status()
}

#[tauri::command]
fn set_soundboard_overlap(allow: bool, state: State<AppState>) -> EngineStatus {
    state.config.write().allow_soundboard_overlap = allow;
    state.save_config();
    state.get_status()
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("Only https:// URLs are supported".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn get_ai_status(state: State<AppState>) -> AiRuntimeStatus {
    state.get_ai_status()
}

#[tauri::command]
async fn install_ai_runtime(app: AppHandle) -> Result<AiRuntimeStatus, String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_clone.state::<AppState>();
        install_runtime_and_base(&app_clone, &state.ai_dirs)?;
        Ok(state.get_ai_status())
    })
    .await
    .map_err(|e| format!("AI runtime install task failed: {e}"))?
}

#[tauri::command]
async fn download_ai_base_model(
    app: AppHandle,
    kind: String,
) -> Result<AiRuntimeStatus, String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_clone.state::<AppState>();
        download_base_model(&app_clone, &state.ai_dirs, &kind)?;
        Ok(state.get_ai_status())
    })
    .await
    .map_err(|e| format!("AI base model task failed: {e}"))?
}

#[tauri::command]
async fn download_starter_ai_voice(
    app: AppHandle,
    starter_id: String,
) -> Result<(Vec<AiVoiceModelMeta>, AiRuntimeStatus), String> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_clone.state::<AppState>();
        let meta = download_starter_voice(&app_clone, &state.ai_dirs, &starter_id)?;
        {
            let mut cfg = state.config.write();
            cfg.ai_voices
                .retain(|v| v.source_id.as_deref() != Some(starter_id.as_str()) && v.id != meta.id);
            cfg.ai_voices.push(meta);
        }
        state.save_config();
        let voices = state.config.read().ai_voices.clone();
        Ok((voices, state.get_ai_status()))
    })
    .await
    .map_err(|e| format!("Starter AI voice download failed: {e}"))?
}

#[tauri::command]
async fn import_ai_voice_onnx(
    app: AppHandle,
    file_path: String,
    custom_name: Option<String>,
) -> Result<Vec<AiVoiceModelMeta>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let p = Path::new(&file_path);
        let meta = build_voice_meta(
            &state.ai_dirs,
            p,
            custom_name.filter(|s| !s.trim().is_empty()),
            None,
            None,
            None,
            0.0,
            None,
            None,
        )?;
        {
            let mut cfg = state.config.write();
            cfg.ai_voices.retain(|v| v.file_path != meta.file_path);
            cfg.ai_voices.push(meta);
        }
        state.save_config();
        let voices = state.config.read().ai_voices.clone();
        Ok(voices)
    })
    .await
    .map_err(|e| format!("Import ONNX task failed: {e}"))?
}

#[tauri::command]
fn delete_ai_voice(
    voice_id: String,
    state: State<AppState>,
) -> (Vec<AiVoiceModelMeta>, AiRuntimeStatus) {
    let was_active = state.config.read().active_ai_voice_id.as_deref() == Some(voice_id.as_str());
    {
        let mut cfg = state.config.write();
        if let Some(pos) = cfg.ai_voices.iter().position(|v| v.id == voice_id) {
            let removed = cfg.ai_voices.remove(pos);
            if removed.source_id.is_some() {
                let _ = fs::remove_file(&removed.file_path);
            }
        }
        if was_active {
            cfg.active_ai_voice_id = None;
        }
    }
    if was_active {
        state.ai_worker.unload();
    }
    state.save_config();
    (state.config.read().ai_voices.clone(), state.get_ai_status())
}

#[tauri::command]
async fn select_ai_voice(
    app: AppHandle,
    voice_id: Option<String>,
) -> Result<(EngineStatus, f32), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let pitch_to_use = match voice_id {
            Some(ref id) => {
                let mut cfg = state.config.write();
                let voice = cfg
                    .ai_voices
                    .iter()
                    .find(|v| &v.id == id)
                    .cloned()
                    .ok_or_else(|| "Selected AI voice not found".to_string())?;
                cfg.active_ai_voice_id = Some(id.clone());
                cfg.ai_pitch_shift = voice.default_pitch_shift;
                voice.default_pitch_shift
            }
            None => {
                let mut cfg = state.config.write();
                cfg.active_ai_voice_id = None;
                cfg.ai_pitch_shift
            }
        };

        let sr = state
            .engine
            .metrics
            .sample_rate
            .load(Ordering::Relaxed)
            .max(48_000);
        if let Err(err) = state.sync_ai_worker(sr) {
            state.config.write().active_ai_voice_id = None;
            state.save_config();
            return Err(err);
        }
        state.save_config();
        Ok((state.get_status(), pitch_to_use))
    })
    .await
    .map_err(|e| format!("AI voice selection failed: {e}"))?
}

#[tauri::command]
async fn update_ai_settings(
    app: AppHandle,
    pitch_shift: f32,
    chunk_ms: u32,
    use_directml: bool,
    use_rmvpe: bool,
    wet_mix: f32,
) -> Result<EngineStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let reload_needed = {
            let mut cfg = state.config.write();
            let dml_changed = cfg.ai_use_directml != use_directml;
            cfg.ai_pitch_shift = pitch_shift.clamp(-24.0, 24.0);
            cfg.ai_chunk_ms = chunk_ms.clamp(120, 360);
            cfg.ai_use_directml = use_directml;
            cfg.ai_use_rmvpe = use_rmvpe;
            cfg.ai_wet_mix = wet_mix.clamp(0.0, 1.0);
            let saved_pitch = cfg.ai_pitch_shift;
            if let Some(active_id) = cfg.active_ai_voice_id.clone() {
                if let Some(v) = cfg.ai_voices.iter_mut().find(|v| v.id == active_id) {
                    v.default_pitch_shift = saved_pitch;
                }
            }
            dml_changed && cfg.active_ai_voice_id.is_some()
        };

        if reload_needed {
            let sr = state
                .engine
                .metrics
                .sample_rate
                .load(Ordering::Relaxed)
                .max(48_000);
            state.sync_ai_worker(sr)?;
        } else {
            state
                .ai_worker
                .update_params(pitch_shift, wet_mix, use_rmvpe, chunk_ms);
        }
        state.save_config();
        Ok(state.get_status())
    })
    .await
    .map_err(|e| format!("Update AI settings failed: {e}"))?
}

#[tauri::command]
fn set_global_control_hotkeys(
    app: AppHandle,
    mute_hotkey: Option<String>,
    bypass_hotkey: Option<String>,
    stop_all_hotkey: Option<String>,
    state: State<AppState>,
) -> Vec<String> {
    {
        let mut cfg = state.config.write();
        cfg.mute_hotkey = mute_hotkey.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        cfg.bypass_hotkey = bypass_hotkey
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        cfg.stop_all_hotkey = stop_all_hotkey
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    state.save_config();
    state.sync_shortcuts(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        handle_shortcut_id(app, shortcut.id());
                    }
                })
                .build(),
        )
        .setup(|app| {
            let state = AppState::init(app.handle());
            let _ = state.sync_shortcuts(app.handle());
            app.manage(state);

            let open_i = MenuItem::with_id(app, "tray-open", "Open OpenVox", true, None::<&str>)?;
            let mute_i = MenuItem::with_id(app, "tray-mute", "Toggle Mic Mute", true, None::<&str>)?;
            let bypass_i =
                MenuItem::with_id(app, "tray-bypass", "Toggle Voice FX", true, None::<&str>)?;
            let stop_i =
                MenuItem::with_id(app, "tray-stop-engine", "Stop Audio Engine", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "tray-quit", "Quit OpenVox", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &mute_i, &bypass_i, &stop_i, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::with_id("openvox-tray")
                .tooltip("OpenVox — Voice Changer & Soundboard")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "tray-open" => show_main_window(app),
                    "tray-mute" => {
                        let st = app.state::<AppState>();
                        {
                            let mut p = st.params.write();
                            p.mic_muted = !p.mic_muted;
                        }
                        st.save_config();
                        let _ = app.emit("openvox-state-changed", "params");
                    }
                    "tray-bypass" => {
                        let st = app.state::<AppState>();
                        {
                            let mut p = st.params.write();
                            p.bypass = !p.bypass;
                        }
                        st.save_config();
                        let _ = app.emit("openvox-state-changed", "params");
                    }
                    "tray-stop-engine" => {
                        let st = app.state::<AppState>();
                        st.stop_engine();
                        let _ = app.emit("openvox-state-changed", "engine");
                    }
                    "tray-quit" => {
                        let st = app.state::<AppState>();
                        st.quitting.store(true, Ordering::Relaxed);
                        st.ai_worker.unload();
                        st.stop_engine();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let st = window.app_handle().state::<AppState>();
                if !st.quitting.load(Ordering::Relaxed) && st.config.read().minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            refresh_devices,
            start_engine,
            stop_engine,
            get_engine_status,
            update_dsp_params,
            set_theme_preferences,
            save_custom_preset,
            delete_custom_preset,
            set_preset_hotkey,
            export_presets_json,
            import_presets_json,
            add_soundboard_clips,
            update_soundboard_clip,
            remove_soundboard_clip,
            trigger_soundboard_clip,
            stop_soundboard_clip,
            stop_all_soundboard_clips,
            set_soundboard_overlap,
            set_global_control_hotkeys,
            install_vb_cable,
            set_auto_switch_default_mic,
            start_recording,
            stop_recording,
            get_recording_status,
            clear_recording,
            play_recording,
            save_recording_wav,
            add_recording_to_soundboard,
            open_external_url,
            get_ai_status,
            install_ai_runtime,
            download_ai_base_model,
            download_starter_ai_voice,
            import_ai_voice_onnx,
            delete_ai_voice,
            select_ai_voice,
            update_ai_settings,
        ])
        .build(tauri::generate_context!())
        .expect("error while building OpenVox")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let st = app_handle.state::<AppState>();
                st.ai_worker.unload();
                st.stop_engine();
            }
        });
}
