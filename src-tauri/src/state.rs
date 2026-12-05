use std::collections::HashMap;
use std::f32::consts::PI;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use std::sync::Arc;

use parking_lot::{Mutex, RwLock};
use ringbuf::traits::{Consumer, Split};
use ringbuf::{HeapCons, HeapRb};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
use uuid::Uuid;

use crate::ai_manager::{collect_ai_status, AiDirectories, AiRuntimeStatus, AiVoiceModelMeta};
use crate::audio::ai_vc::{AiWorkerHandle, AiWorkerLoadSpec};
use crate::audio::dsp::db_to_lin;
use crate::audio::engine::{is_virtual_audio_name, AudioEngineHandle};
use crate::audio::soundboard::{decode_audio_file, DecodedClip};
use crate::audio::win_routing::{
    find_matching_virtual_capture_id, get_default_capture_endpoint, list_active_capture_endpoints,
    set_default_capture_endpoint,
};
use crate::audio::{
    DspParams, EngineStartRequest, EngineStatus, SoundboardClipMeta, VoicePreset,
};
use crate::presets::builtin_presets;

fn default_legacy_theme_version() -> u32 {
    0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[serde(default)]
pub struct PersistedConfig {
    pub input_device: Option<String>,
    pub virtual_output_device: Option<String>,
    pub monitor_output_device: Option<String>,
    pub active_preset_id: String,
    pub params: DspParams,
    pub custom_presets: Vec<VoicePreset>,
    pub builtin_hotkeys: HashMap<String, String>,
    pub soundboard_clips: Vec<SoundboardClipMeta>,
    pub allow_soundboard_overlap: bool,
    pub mute_hotkey: Option<String>,
    pub bypass_hotkey: Option<String>,
    pub stop_all_hotkey: Option<String>,
    pub initialized_starter_pack: bool,
    pub theme_mode: String,
    pub theme_accent: String,
    pub compact_grid: bool,
    pub minimize_to_tray: bool,
    #[serde(default = "default_legacy_theme_version")]
    pub theme_version: u32,
    pub ai_voices: Vec<AiVoiceModelMeta>,
    pub active_ai_voice_id: Option<String>,
    pub ai_use_directml: bool,
    pub ai_pitch_shift: f32,
    pub ai_chunk_ms: u32,
    pub ai_use_rmvpe: bool,
    pub ai_wet_mix: f32,
    pub auto_switch_default_mic: bool,
    pub restore_default_mic_id: Option<String>,
}

impl Default for PersistedConfig {
    fn default() -> Self {
        Self {
            input_device: None,
            virtual_output_device: None,
            monitor_output_device: None,
            active_preset_id: "builtin-clean-studio".to_string(),
            params: DspParams::default(),
            custom_presets: Vec::new(),
            builtin_hotkeys: HashMap::new(),
            soundboard_clips: Vec::new(),
            allow_soundboard_overlap: true,
            mute_hotkey: None,
            bypass_hotkey: None,
            stop_all_hotkey: None,
            initialized_starter_pack: false,
            theme_mode: "obsidian".to_string(),
            theme_accent: "#c8f53d".to_string(),
            compact_grid: false,
            minimize_to_tray: true,
            theme_version: 3,
            ai_voices: Vec::new(),
            active_ai_voice_id: None,
            ai_use_directml: true,
            ai_pitch_shift: 0.0,
            ai_chunk_ms: 240,
            ai_use_rmvpe: false,
            ai_wet_mix: 1.0,
            auto_switch_default_mic: true,
            restore_default_mic_id: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum ShortcutAction {
    TriggerClip(String),
    SelectPreset(String),
    ToggleMute,
    ToggleBypass,
    StopAllClips,
}

pub struct AppState {
    pub engine: AudioEngineHandle,
    pub ai_worker: AiWorkerHandle,
    pub ai_dirs: AiDirectories,
    pub params: Arc<RwLock<DspParams>>,
    pub config: RwLock<PersistedConfig>,
    pub decoded_clips: RwLock<HashMap<String, DecodedClip>>,
    pub active_token_to_clip: RwLock<HashMap<u64, String>>,
    pub shortcut_actions: RwLock<HashMap<u32, ShortcutAction>>,
    pub config_path: PathBuf,
    pub rec_cons: Mutex<Option<HeapCons<f32>>>,
    pub recorded_pcm: Mutex<Vec<f32>>,
    pub recorded_sr: Mutex<u32>,
    pub quitting: AtomicBool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub recording: bool,
    pub duration_ms: u64,
    pub peak_level: f32,
    pub has_recording: bool,
}

impl AppState {
    pub fn init(app: &AppHandle) -> Self {
        let data_dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from("."));
        let _ = fs::create_dir_all(&data_dir);
        let config_path = data_dir.join("openvox_config.json");
        let starter_dir = data_dir.join("starter_clips");
        let ai_dirs = AiDirectories::from_config_dir(&data_dir);
        let _ = ai_dirs.ensure_dirs();

        let mut cfg: PersistedConfig = fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        for v in &mut cfg.ai_voices {
            v.exists = Path::new(&v.file_path).is_file();
        }

        // Crash recovery: if a previous run died while Windows Default Mic was swapped to Virtual Mic, restore user's real mic
        if let Some(restore_id) = cfg.restore_default_mic_id.take() {
            let _ = set_default_capture_endpoint(&restore_id);
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = fs::write(&config_path, json);
            }
        }

        if cfg.theme_version < 3 {
            if cfg.theme_accent.eq_ignore_ascii_case("#00e5ff") {
                cfg.theme_accent = "#c8f53d".to_string();
            }
            cfg.theme_version = 3;
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = fs::write(&config_path, json);
            }
        }

        if !cfg.initialized_starter_pack {
            if let Ok(starter_clips) = create_starter_pack(&starter_dir) {
                cfg.soundboard_clips.extend(starter_clips);
            }
            cfg.initialized_starter_pack = true;
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = fs::write(&config_path, json);
            }
        }

        let params = Arc::new(RwLock::new(cfg.params));
        let state = Self {
            engine: AudioEngineHandle::new(),
            ai_worker: AiWorkerHandle::spawn(),
            ai_dirs,
            params,
            config: RwLock::new(cfg),
            decoded_clips: RwLock::new(HashMap::new()),
            active_token_to_clip: RwLock::new(HashMap::new()),
            shortcut_actions: RwLock::new(HashMap::new()),
            config_path,
            rec_cons: Mutex::new(None),
            recorded_pcm: Mutex::new(Vec::new()),
            recorded_sr: Mutex::new(48000),
            quitting: AtomicBool::new(false),
        };

        state.reload_all_clips(48000);
        state
    }

    pub fn save_config(&self) {
        let mut cfg = self.config.write();
        cfg.params = *self.params.read();
        if let Ok(json) = serde_json::to_string_pretty(&*cfg) {
            let _ = fs::write(&self.config_path, json);
        }
    }

    pub fn reload_all_clips(&self, target_sr: u32) {
        let clips = self.config.read().soundboard_clips.clone();
        let mut decoded_map = HashMap::new();
        let mut updated_metas = Vec::with_capacity(clips.len());

        for mut meta in clips {
            match decode_audio_file(Path::new(&meta.file_path), target_sr) {
                Ok(decoded) => {
                    meta.duration_ms = decoded.duration_ms;
                    meta.loaded = true;
                    meta.error = None;
                    decoded_map.insert(meta.id.clone(), decoded);
                }
                Err(err) => {
                    meta.loaded = false;
                    meta.error = Some(err);
                }
            }
            updated_metas.push(meta);
        }

        *self.decoded_clips.write() = decoded_map;
        self.config.write().soundboard_clips = updated_metas;
    }

    pub fn all_presets(&self) -> Vec<VoicePreset> {
        let cfg = self.config.read();
        let mut all: Vec<VoicePreset> = builtin_presets()
            .into_iter()
            .map(|mut p| {
                if let Some(hk) = cfg.builtin_hotkeys.get(&p.id) {
                    p.hotkey = Some(hk.clone());
                }
                p
            })
            .collect();
        all.extend(cfg.custom_presets.clone());
        all
    }

    pub fn sync_shortcuts(&self, app: &AppHandle) -> Vec<String> {
        let _ = app.global_shortcut().unregister_all();
        let mut map = HashMap::new();
        let mut warnings = Vec::new();

        let cfg = self.config.read().clone();
        let mut register_one = |hk_opt: Option<&String>, action: ShortcutAction| {
            let Some(hk) = hk_opt.map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                return;
            };
            match hk.parse::<Shortcut>() {
                Ok(shortcut) => {
                    if let Err(e) = app.global_shortcut().register(shortcut) {
                        warnings.push(format!("Shortcut '{hk}' failed to register: {e}"));
                    } else {
                        map.insert(shortcut.id(), action);
                    }
                }
                Err(e) => warnings.push(format!("Invalid shortcut '{hk}': {e}")),
            }
        };

        register_one(cfg.mute_hotkey.as_ref(), ShortcutAction::ToggleMute);
        register_one(cfg.bypass_hotkey.as_ref(), ShortcutAction::ToggleBypass);
        register_one(cfg.stop_all_hotkey.as_ref(), ShortcutAction::StopAllClips);

        for clip in &cfg.soundboard_clips {
            register_one(
                clip.hotkey.as_ref(),
                ShortcutAction::TriggerClip(clip.id.clone()),
            );
        }

        for preset in self.all_presets() {
            register_one(
                preset.hotkey.as_ref(),
                ShortcutAction::SelectPreset(preset.id.clone()),
            );
        }

        *self.shortcut_actions.write() = map;
        warnings
    }

    pub fn trigger_clip(&self, clip_id: &str) -> Result<(), String> {
        let (meta, allow_overlap) = {
            let cfg = self.config.read();
            let meta = cfg
                .soundboard_clips
                .iter()
                .find(|c| c.id == clip_id)
                .cloned()
                .ok_or_else(|| "Clip not found".to_string())?;
            (meta, cfg.allow_soundboard_overlap)
        };

        let samples = {
            let clips = self.decoded_clips.read();
            clips
                .get(clip_id)
                .map(|c| Arc::clone(&c.samples))
                .ok_or_else(|| "Audio clip failed to load".to_string())?
        };

        let gain = db_to_lin(meta.volume_db);
        let token = self
            .engine
            .send_soundboard_play(samples, gain, !allow_overlap)?;
        self.active_token_to_clip
            .write()
            .insert(token, clip_id.to_string());
        Ok(())
    }

    pub fn stop_clip(&self, clip_id: &str) {
        let tokens: Vec<u64> = self
            .active_token_to_clip
            .read()
            .iter()
            .filter_map(|(&tok, cid)| if cid == clip_id { Some(tok) } else { None })
            .collect();
        for tok in tokens {
            self.engine.send_soundboard_stop_token(tok);
        }
    }

    pub fn stop_all_clips(&self) {
        self.engine.send_soundboard_stop_all();
    }

    pub fn get_status(&self) -> EngineStatus {
        self.engine.drain_recycled();
        let active_tokens = self.engine.sb_tracker.active_tokens();

        // Prune finished token mappings
        {
            let mut map = self.active_token_to_clip.write();
            map.retain(|tok, _| active_tokens.contains(tok));
        }

        let active_clips: Vec<String> = {
            let map = self.active_token_to_clip.read();
            let mut ids: Vec<String> = active_tokens
                .iter()
                .filter_map(|t| map.get(t).cloned())
                .collect();
            ids.sort();
            ids.dedup();
            ids
        };

        let active_info = self.engine.active_info.read().clone();
        let vb_cable_detected = self
            .engine
            .metrics
            .vb_cable_detected
            .load(std::sync::atomic::Ordering::Relaxed);

        let active_ai_voice_id = self.config.read().active_ai_voice_id.clone();

        let (allow_overlap, auto_switch_default_mic, default_mic_switched) = {
            let cfg = self.config.read();
            (
                cfg.allow_soundboard_overlap,
                cfg.auto_switch_default_mic,
                cfg.restore_default_mic_id.is_some(),
            )
        };

        EngineStatus {
            running: self.engine.metrics.running.load(std::sync::atomic::Ordering::Relaxed),
            input_device: active_info.as_ref().map(|i| i.input_device.clone()),
            virtual_output_device: active_info
                .as_ref()
                .and_then(|i| i.virtual_output_device.clone()),
            monitor_output_device: active_info
                .as_ref()
                .and_then(|i| i.monitor_output_device.clone()),
            sample_rate: self
                .engine
                .metrics
                .sample_rate
                .load(std::sync::atomic::Ordering::Relaxed),
            input_level: self.engine.metrics.input_peak(),
            output_level: self.engine.metrics.output_peak(),
            gate_open: self
                .engine
                .metrics
                .gate_open
                .load(std::sync::atomic::Ordering::Relaxed),
            active_clips,
            allow_soundboard_overlap: allow_overlap,
            vb_cable_detected,
            auto_switch_default_mic,
            default_mic_switched,
            error: self.engine.metrics.last_error.read().clone(),
            ai_active: self
                .ai_worker
                .metrics
                .active
                .load(std::sync::atomic::Ordering::Acquire),
            ai_loading: self
                .ai_worker
                .metrics
                .loading
                .load(std::sync::atomic::Ordering::Acquire),
            ai_voice_id: active_ai_voice_id,
            ai_voice_name: self.ai_worker.metrics.voice_name.lock().clone(),
            ai_provider: self.ai_worker.metrics.provider_name.lock().clone(),
            ai_latency_ms: self
                .ai_worker
                .metrics
                .latency_ms
                .load(std::sync::atomic::Ordering::Relaxed),
            ai_error: self.ai_worker.metrics.last_error.lock().clone(),
        }
    }

    pub fn get_ai_status(&self) -> AiRuntimeStatus {
        let mut cfg = self.config.write();
        for v in &mut cfg.ai_voices {
            v.exists = Path::new(&v.file_path).is_file();
        }
        collect_ai_status(&self.ai_dirs, &cfg.ai_voices)
    }

    pub fn sync_ai_worker(&self, sample_rate: u32) -> Result<(), String> {
        let (voice_opt, use_directml, pitch_shift, chunk_ms, use_rmvpe, wet_mix) = {
            let cfg = self.config.read();
            let voice = cfg.active_ai_voice_id.as_ref().and_then(|id| {
                cfg.ai_voices.iter().find(|v| &v.id == id).cloned()
            });
            (
                voice,
                cfg.ai_use_directml,
                cfg.ai_pitch_shift,
                cfg.ai_chunk_ms,
                cfg.ai_use_rmvpe,
                cfg.ai_wet_mix,
            )
        };

        match voice_opt {
            Some(voice) => {
                let model_path = PathBuf::from(&voice.file_path);
                if !model_path.is_file() {
                    return Err(format!("AI voice file missing: {}", voice.file_path));
                }
                self.ai_worker.load_voice(AiWorkerLoadSpec {
                    voice_name: voice.name,
                    model_path,
                    runtime_dir: self.ai_dirs.runtime.clone(),
                    vec768_path: self.ai_dirs.vec768_path(),
                    vec256_path: self.ai_dirs.vec256_path(),
                    rmvpe_path: self.ai_dirs.rmvpe_path(),
                    engine_sample_rate: sample_rate.max(16_000),
                    use_directml,
                    use_rmvpe,
                    pitch_shift_semitones: pitch_shift,
                    chunk_ms,
                    wet_mix,
                })
            }
            None => {
                self.ai_worker.unload();
                Ok(())
            }
        }
    }

    pub fn apply_auto_default_mic(&self, virtual_out_name: Option<&str>) {
        let enabled = self.config.read().auto_switch_default_mic;
        if !enabled {
            self.restore_default_mic();
            return;
        }
        let Some(virt_out) = virtual_out_name.filter(|s| !s.is_empty()) else {
            self.restore_default_mic();
            return;
        };
        let Ok(captures) = list_active_capture_endpoints() else {
            return;
        };
        let Some(target_id) = find_matching_virtual_capture_id(&captures, virt_out) else {
            return;
        };
        if let Ok((cur_id, cur_name)) = get_default_capture_endpoint() {
            if cur_id != target_id && !is_virtual_audio_name(&cur_name) {
                self.config.write().restore_default_mic_id = Some(cur_id);
                self.save_config();
            }
        }
        let _ = set_default_capture_endpoint(&target_id);
    }

    pub fn restore_default_mic(&self) {
        let restore_id = self.config.write().restore_default_mic_id.take();
        if let Some(id) = restore_id {
            let _ = set_default_capture_endpoint(&id);
            self.save_config();
        }
    }

    pub fn stop_engine(&self) {
        self.engine.metrics.rec_active.store(false, std::sync::atomic::Ordering::Release);
        self.drain_recording();
        self.engine.stop();
        self.restore_default_mic();
    }

    pub fn start_recording(&self) -> Result<RecordingStatus, String> {
        if !self.engine.metrics.running.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Start the audio engine first to record your voice.".to_string());
        }
        let sr = self
            .engine
            .metrics
            .sample_rate
            .load(std::sync::atomic::Ordering::Relaxed)
            .max(16_000);
        let rb = HeapRb::<f32>::new(sr as usize * 60);
        let (prod, cons) = rb.split();
        *self.recorded_pcm.lock() = Vec::with_capacity(sr as usize * 10);
        *self.recorded_sr.lock() = sr;
        *self.rec_cons.lock() = Some(cons);
        *self.engine.rec_prod.lock() = Some(prod);
        self.engine
            .metrics
            .rec_active
            .store(true, std::sync::atomic::Ordering::Release);
        Ok(self.recording_status())
    }

    pub fn drain_recording(&self) -> f32 {
        let mut peak = 0.0_f32;
        let max_samples = (*self.recorded_sr.lock() as usize) * 45;
        let mut cons_guard = self.rec_cons.lock();
        if let Some(cons) = cons_guard.as_mut() {
            let mut buf = [0.0_f32; 4096];
            let mut pcm = self.recorded_pcm.lock();
            loop {
                let n = cons.pop_slice(&mut buf);
                if n == 0 {
                    break;
                }
                for &s in &buf[..n] {
                    peak = peak.max(s.abs());
                }
                if pcm.len() < max_samples {
                    let take = n.min(max_samples - pcm.len());
                    pcm.extend_from_slice(&buf[..take]);
                }
            }
            if pcm.len() >= max_samples {
                self.engine
                    .metrics
                    .rec_active
                    .store(false, std::sync::atomic::Ordering::Release);
            }
        }
        peak
    }

    pub fn stop_recording(&self) -> RecordingStatus {
        self.engine
            .metrics
            .rec_active
            .store(false, std::sync::atomic::Ordering::Release);
        let _ = self.drain_recording();
        *self.engine.rec_prod.lock() = None;
        *self.rec_cons.lock() = None;
        self.recording_status()
    }

    pub fn clear_recording(&self) -> RecordingStatus {
        self.stop_recording();
        self.recorded_pcm.lock().clear();
        self.recording_status()
    }

    pub fn recording_status(&self) -> RecordingStatus {
        let peak_level = self.drain_recording();
        let recording = self
            .engine
            .metrics
            .rec_active
            .load(std::sync::atomic::Ordering::Relaxed);
        let sr = (*self.recorded_sr.lock()).max(1);
        let len = self.recorded_pcm.lock().len();
        let duration_ms = ((len as u64) * 1000) / (sr as u64);
        RecordingStatus {
            recording,
            duration_ms,
            peak_level,
            has_recording: len > 0,
        }
    }

    pub fn start_engine(&self, req: EngineStartRequest) -> Result<EngineStatus, String> {
        {
            let mut cfg = self.config.write();
            cfg.input_device = req.input_device.clone();
            cfg.virtual_output_device = req.virtual_output_device.clone();
            cfg.monitor_output_device = req.monitor_output_device.clone();
        }
        let info = self.engine.start(
            req,
            Arc::clone(&self.params),
            Arc::clone(&self.ai_worker.metrics),
            Arc::clone(&self.ai_worker.bridge),
        )?;
        self.reload_all_clips(info.sample_rate);
        if self.config.read().active_ai_voice_id.is_some() {
            let _ = self.sync_ai_worker(info.sample_rate);
        }
        self.apply_auto_default_mic(info.virtual_output_device.as_deref());
        self.save_config();
        Ok(self.get_status())
    }
}

pub fn handle_shortcut_id(app: &AppHandle, id: u32) {
    let state = app.state::<AppState>();
    let action = state.shortcut_actions.read().get(&id).cloned();
    let Some(action) = action else {
        return;
    };

    match action {
        ShortcutAction::TriggerClip(clip_id) => {
            let _ = state.trigger_clip(&clip_id);
            let _ = app.emit("openvox-state-changed", "clip");
        }
        ShortcutAction::SelectPreset(preset_id) => {
            if let Some(preset) = state.all_presets().into_iter().find(|p| p.id == preset_id) {
                {
                    let mut p = state.params.write();
                    let keep_mute = p.mic_muted;
                    let keep_hear = p.hear_myself;
                    let keep_bypass = p.bypass;
                    let keep_sb_mic = p.soundboard_mic_gain_db;
                    let keep_sb_mon = p.soundboard_monitor_gain_db;
                    let keep_mon_mic = p.monitor_mic_gain_db;
                    *p = preset.params;
                    p.mic_muted = keep_mute;
                    p.hear_myself = keep_hear;
                    p.bypass = keep_bypass;
                    p.soundboard_mic_gain_db = keep_sb_mic;
                    p.soundboard_monitor_gain_db = keep_sb_mon;
                    p.monitor_mic_gain_db = keep_mon_mic;
                }
                {
                    let mut cfg = state.config.write();
                    cfg.active_preset_id = preset_id;
                    cfg.active_ai_voice_id = None;
                }
                state.ai_worker.unload();
                state.save_config();
                let _ = app.emit("openvox-state-changed", "preset");
            }
        }
        ShortcutAction::ToggleMute => {
            {
                let mut p = state.params.write();
                p.mic_muted = !p.mic_muted;
            }
            state.save_config();
            let _ = app.emit("openvox-state-changed", "params");
        }
        ShortcutAction::ToggleBypass => {
            {
                let mut p = state.params.write();
                p.bypass = !p.bypass;
            }
            state.save_config();
            let _ = app.emit("openvox-state-changed", "params");
        }
        ShortcutAction::StopAllClips => {
            state.stop_all_clips();
            let _ = app.emit("openvox-state-changed", "clip");
        }
    }
}

pub fn write_wav_mono(path: &Path, sr: u32, samples: &[f32]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut f = File::create(path).map_err(|e| format!("Failed creating WAV file: {e}"))?;
    let num_samples = samples.len() as u32;
    let data_bytes = num_samples * 2;
    let riff_size = 36 + data_bytes;

    let _ = f.write_all(b"RIFF");
    let _ = f.write_all(&riff_size.to_le_bytes());
    let _ = f.write_all(b"WAVE");
    let _ = f.write_all(b"fmt ");
    let _ = f.write_all(&16_u32.to_le_bytes());
    let _ = f.write_all(&1_u16.to_le_bytes()); // PCM
    let _ = f.write_all(&1_u16.to_le_bytes()); // Mono
    let _ = f.write_all(&sr.to_le_bytes());
    let _ = f.write_all(&(sr * 2).to_le_bytes());
    let _ = f.write_all(&2_u16.to_le_bytes());
    let _ = f.write_all(&16_u16.to_le_bytes());
    let _ = f.write_all(b"data");
    let _ = f.write_all(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let _ = f.write_all(&clamped.to_le_bytes());
    }
    Ok(())
}

fn write_wav_mono_48k(path: &Path, samples: &[f32]) -> Result<(), String> {
    write_wav_mono(path, 48000, samples)
}

fn create_starter_pack(dir: &Path) -> Result<Vec<SoundboardClipMeta>, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Cannot create starter dir: {e}"))?;
    let sr = 48000.0_f32;

    // 1. Censor Bleep (1000 Hz)
    let bleep_len = (0.75 * sr) as usize;
    let bleep: Vec<f32> = (0..bleep_len)
        .map(|i| {
            let t = i as f32 / sr;
            let env = (i as f32 / 300.0).min(1.0) * ((bleep_len - i) as f32 / 600.0).min(1.0);
            (2.0 * PI * 1000.0 * t).sin() * 0.48 * env
        })
        .collect();

    // 2. Retro Coin Chime
    let coin_len = (0.45 * sr) as usize;
    let coin: Vec<f32> = (0..coin_len)
        .map(|i| {
            let t = i as f32 / sr;
            let freq = if t < 0.085 { 987.77 } else { 1318.51 };
            let env = (-t * 6.5).exp() * (i as f32 / 150.0).min(1.0);
            let sq = (2.0 * PI * freq * t).sin().signum() * 0.3 + (2.0 * PI * freq * t).sin() * 0.7;
            sq * 0.42 * env
        })
        .collect();

    // 3. Sci-Fi Laser Ping
    let laser_len = (0.42 * sr) as usize;
    let mut phase = 0.0_f32;
    let laser: Vec<f32> = (0..laser_len)
        .map(|i| {
            let t = i as f32 / sr;
            let freq = 1400.0 * (-t * 7.5).exp() + 140.0;
            phase += freq / sr;
            let env = (-t * 4.5).exp() * (i as f32 / 100.0).min(1.0);
            (2.0 * PI * phase).sin() * 0.55 * env
        })
        .collect();

    // 4. Dramatic Sub Boom
    let boom_len = (1.1 * sr) as usize;
    let mut boom_phase = 0.0_f32;
    let boom: Vec<f32> = (0..boom_len)
        .map(|i| {
            let t = i as f32 / sr;
            let freq = 120.0 * (-t * 4.0).exp() + 42.0;
            boom_phase += freq / sr;
            let env = (-t * 2.4).exp() * (i as f32 / 250.0).min(1.0);
            ((2.0 * PI * boom_phase).sin() * 1.4).tanh() * 0.65 * env
        })
        .collect();

    let defs = [
        ("Censor Bleep", "censor_bleep.wav", &bleep, "#ef4444"),
        ("Retro Coin", "retro_coin.wav", &coin, "#eab308"),
        ("Laser Zap", "laser_zap.wav", &laser, "#22d3ee"),
        ("Sub Boom", "sub_boom.wav", &boom, "#a855f7"),
    ];

    let mut metas = Vec::new();
    for (name, file, samples, color) in defs {
        let p = dir.join(file);
        write_wav_mono_48k(&p, samples)?;
        metas.push(SoundboardClipMeta {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            file_path: p.to_string_lossy().to_string(),
            duration_ms: ((samples.len() as f32 / sr) * 1000.0).round() as u64,
            hotkey: None,
            volume_db: -2.0,
            color: color.to_string(),
            loaded: true,
            error: None,
        });
    }

    Ok(metas)
}
