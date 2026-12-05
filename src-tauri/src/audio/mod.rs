pub mod ai_vc;
pub mod dsp;
pub mod engine;
pub mod soundboard;
pub mod win_routing;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevicesList {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DspParams {
    pub bypass: bool,
    pub mic_muted: bool,
    pub hear_myself: bool,
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub monitor_mic_gain_db: f32,
    pub soundboard_mic_gain_db: f32,
    pub soundboard_monitor_gain_db: f32,
    pub noise_gate_enabled: bool,
    pub noise_gate_threshold_db: f32,
    pub pitch_semitones: f32,
    pub pitch_mix: f32,
    pub sub_octave_mix: f32,
    pub formant_tilt: f32,
    pub robot_freq_hz: f32,
    pub robot_mix: f32,
    pub comb_robot_mix: f32,
    pub drive_amount: f32,
    pub bitcrush_bits: f32,
    pub downsample_factor: f32,
    pub bitcrush_mix: f32,
    pub radio_filter_enabled: bool,
    pub radio_low_hz: f32,
    pub radio_high_hz: f32,
    pub chorus_mix: f32,
    pub reverb_mix: f32,
    pub reverb_room: f32,
}

impl Default for DspParams {
    fn default() -> Self {
        Self {
            bypass: false,
            mic_muted: false,
            hear_myself: false,
            input_gain_db: 0.0,
            output_gain_db: 0.0,
            monitor_mic_gain_db: -4.0,
            soundboard_mic_gain_db: -3.0,
            soundboard_monitor_gain_db: -3.0,
            noise_gate_enabled: true,
            noise_gate_threshold_db: -48.0,
            pitch_semitones: 0.0,
            pitch_mix: 1.0,
            sub_octave_mix: 0.0,
            formant_tilt: 0.0,
            robot_freq_hz: 85.0,
            robot_mix: 0.0,
            comb_robot_mix: 0.0,
            drive_amount: 0.0,
            bitcrush_bits: 16.0,
            downsample_factor: 1.0,
            bitcrush_mix: 0.0,
            radio_filter_enabled: false,
            radio_low_hz: 320.0,
            radio_high_hz: 3200.0,
            chorus_mix: 0.0,
            reverb_mix: 0.0,
            reverb_room: 0.45,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePreset {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub accent: String,
    pub icon: String,
    pub is_builtin: bool,
    pub hotkey: Option<String>,
    pub params: DspParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundboardClipMeta {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub duration_ms: u64,
    pub hotkey: Option<String>,
    pub volume_db: f32,
    pub color: String,
    pub loaded: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub running: bool,
    pub input_device: Option<String>,
    pub virtual_output_device: Option<String>,
    pub monitor_output_device: Option<String>,
    pub sample_rate: u32,
    pub input_level: f32,
    pub output_level: f32,
    pub gate_open: bool,
    pub active_clips: Vec<String>,
    pub allow_soundboard_overlap: bool,
    pub vb_cable_detected: bool,
    pub auto_switch_default_mic: bool,
    pub default_mic_switched: bool,
    pub error: Option<String>,
    pub ai_active: bool,
    pub ai_loading: bool,
    pub ai_voice_id: Option<String>,
    pub ai_voice_name: Option<String>,
    pub ai_provider: String,
    pub ai_latency_ms: u32,
    pub ai_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStartRequest {
    pub input_device: Option<String>,
    pub virtual_output_device: Option<String>,
    pub monitor_output_device: Option<String>,
}
