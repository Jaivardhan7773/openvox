export interface AudioDeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
  isVirtual: boolean;
  sampleRate: number;
  channels: number;
}

export interface AudioDevicesList {
  inputs: AudioDeviceInfo[];
  outputs: AudioDeviceInfo[];
}

export interface DspParams {
  bypass: boolean;
  micMuted: boolean;
  hearMyself: boolean;
  inputGainDb: number;
  outputGainDb: number;
  monitorMicGainDb: number;
  soundboardMicGainDb: number;
  soundboardMonitorGainDb: number;
  noiseGateEnabled: boolean;
  noiseGateThresholdDb: number;
  pitchSemitones: number;
  pitchMix: number;
  subOctaveMix: number;
  formantTilt: number;
  robotFreqHz: number;
  robotMix: number;
  combRobotMix: number;
  driveAmount: number;
  bitcrushBits: number;
  downsampleFactor: number;
  bitcrushMix: number;
  radioFilterEnabled: boolean;
  radioLowHz: number;
  radioHighHz: number;
  chorusMix: number;
  reverbMix: number;
  reverbRoom: number;
}

export interface VoicePreset {
  id: string;
  name: string;
  category: string;
  description: string;
  accent: string;
  icon: string;
  isBuiltin: boolean;
  hotkey: string | null;
  params: DspParams;
}

export interface SoundboardClipMeta {
  id: string;
  name: string;
  filePath: string;
  durationMs: number;
  hotkey: string | null;
  volumeDb: number;
  color: string;
  loaded: boolean;
  error: string | null;
}

export interface EngineStatus {
  running: boolean;
  inputDevice: string | null;
  virtualOutputDevice: string | null;
  monitorOutputDevice: string | null;
  sampleRate: number;
  inputLevel: number;
  outputLevel: number;
  gateOpen: boolean;
  activeClips: string[];
  allowSoundboardOverlap: boolean;
  vbCableDetected: boolean;
  autoSwitchDefaultMic: boolean;
  defaultMicSwitched: boolean;
  error: string | null;
  aiActive: boolean;
  aiLoading: boolean;
  aiVoiceId: string | null;
  aiVoiceName: string | null;
  aiProvider: string;
  aiLatencyMs: number;
  aiError: string | null;
}

export interface AiVoiceModelMeta {
  id: string;
  name: string;
  category: string;
  description: string;
  filePath: string;
  accent: string;
  sampleRate: number;
  vecDim: number;
  hasF0: boolean;
  isFp16: boolean;
  defaultPitchShift: number;
  license: string;
  sourceId: string | null;
  fileSizeBytes: number;
  exists: boolean;
}

export interface StarterAiVoiceOption {
  id: string;
  name: string;
  category: string;
  description: string;
  accent: string;
  fileName: string;
  url: string;
  approxMb: number;
  vecDim: number;
  hasF0: boolean;
  defaultPitchShift: number;
  license: string;
  installed: boolean;
}

export interface AiRuntimeStatus {
  runtimeReady: boolean;
  directmlDllPresent: boolean;
  vec768Ready: boolean;
  vec256Ready: boolean;
  rmvpeReady: boolean;
  aiDir: string;
  downloadActive: boolean;
  starterVoices: StarterAiVoiceOption[];
}

export interface AiDownloadProgress {
  id: string;
  label: string;
  stage: string;
  downloadedBytes: number;
  totalBytes: number | null;
  progress: number;
  done: boolean;
  error: string | null;
}

export interface RecordingStatus {
  recording: boolean;
  durationMs: number;
  peakLevel: number;
  hasRecording: boolean;
}

export interface BootstrapPayload {
  devices: AudioDevicesList;
  status: EngineStatus;
  activePresetId: string;
  params: DspParams;
  presets: VoicePreset[];
  clips: SoundboardClipMeta[];
  savedInputDevice: string | null;
  savedVirtualOutputDevice: string | null;
  savedMonitorOutputDevice: string | null;
  allowSoundboardOverlap: boolean;
  muteHotkey: string | null;
  bypassHotkey: string | null;
  stopAllHotkey: string | null;
  themeMode: ThemeMode;
  themeAccent: string;
  compactGrid: boolean;
  minimizeToTray: boolean;
  aiStatus: AiRuntimeStatus;
  aiVoices: AiVoiceModelMeta[];
  activeAiVoiceId: string | null;
  aiUseDirectml: boolean;
  aiPitchShift: number;
  aiChunkMs: number;
  aiUseRmvpe: boolean;
  aiWetMix: number;
}

export type ThemeMode = "obsidian" | "midnight" | "light" | "warm";

export const DEFAULT_DSP_PARAMS: DspParams = {
  bypass: false,
  micMuted: false,
  hearMyself: false,
  inputGainDb: 0,
  outputGainDb: 0,
  monitorMicGainDb: -4,
  soundboardMicGainDb: -3,
  soundboardMonitorGainDb: -3,
  noiseGateEnabled: true,
  noiseGateThresholdDb: -48,
  pitchSemitones: 0,
  pitchMix: 1,
  subOctaveMix: 0,
  formantTilt: 0,
  robotFreqHz: 85,
  robotMix: 0,
  combRobotMix: 0,
  driveAmount: 0,
  bitcrushBits: 16,
  downsampleFactor: 1,
  bitcrushMix: 0,
  radioFilterEnabled: false,
  radioLowHz: 320,
  radioHighHz: 3200,
  chorusMix: 0,
  reverbMix: 0,
  reverbRoom: 0.45,
};
