import React, { useState } from "react";
import {
  Circle,
  Disc,
  Download,
  Layers,
  Play,
  Plus,
  RotateCcw,
  SlidersHorizontal,
  Square,
  Trash2,
  Volume2,
} from "lucide-react";
import {
  AiRuntimeStatus,
  AiVoiceModelMeta,
  DEFAULT_DSP_PARAMS,
  DspParams,
  EngineStatus,
  RecordingStatus,
  SoundboardClipMeta,
  VoicePreset,
} from "../types";
import { HotkeyRecorder } from "./HotkeyRecorder";
import { hexToRgba, VOICE_ARTWORK, VoiceAvatar } from "./VoiceIcon";

interface RightInspectorProps {
  mode: "voice" | "soundboard";
  activePreset: VoicePreset | null;
  activeAiVoice: AiVoiceModelMeta | null;
  aiStatus: AiRuntimeStatus;
  engineStatus: EngineStatus;
  aiPitchShift: number;
  aiChunkMs: number;
  aiUseDirectml: boolean;
  aiUseRmvpe: boolean;
  aiWetMix: number;
  onUpdateAiSettings: (
    pitchShift: number,
    chunkMs: number,
    useDirectml: boolean,
    useRmvpe: boolean,
    wetMix: number
  ) => void;
  onDeleteAiVoice: (voiceId: string) => Promise<void>;
  recordingStatus: RecordingStatus;
  onStartRec: () => Promise<void>;
  onStopRec: () => Promise<void>;
  onPlayRec: () => Promise<void>;
  onClearRec: () => Promise<void>;
  onSaveRecWav: () => Promise<void>;
  onAddRecToSoundboard: () => Promise<void>;
  params: DspParams;
  onUpdateParams: (next: DspParams, clearPresetMatch?: boolean) => void;
  onSetPresetHotkey: (presetId: string, hotkey: string | null) => Promise<void>;
  onOpenSavePreset: () => void;
  onDeleteCustomPreset: (presetId: string) => Promise<void>;
  selectedClip: SoundboardClipMeta | null;
  isClipPlaying: boolean;
  engineRunning: boolean;
  allowOverlap: boolean;
  onToggleOverlap: (allow: boolean) => Promise<void>;
  onTriggerClip: (clipId: string) => Promise<void>;
  onStopClip: (clipId: string) => Promise<void>;
  onUpdateClip: (clip: SoundboardClipMeta) => Promise<void>;
  onRemoveClip: (clipId: string) => Promise<void>;
}

const PAD_COLORS = ["#c8f53d", "#00e5ff", "#f97316", "#a855f7", "#ec4899", "#eab308", "#ef4444"];

interface BarSliderProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  display: string;
  onChange: (val: number) => void;
}

const BarSlider: React.FC<BarSliderProps> = ({
  label,
  value,
  min,
  max,
  step,
  display,
  onChange,
}) => (
  <div className="bar-control">
    <div className="bar-control-head">
      <span>{label}</span>
      <span className="bar-control-val">{display}</span>
    </div>
    <input
      className="studio-range"
      type="range"
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(parseFloat(e.target.value))}
    />
  </div>
);

export const RightInspector: React.FC<RightInspectorProps> = ({
  mode,
  activePreset,
  activeAiVoice,
  aiStatus,
  engineStatus,
  aiPitchShift,
  aiChunkMs,
  aiUseDirectml,
  aiUseRmvpe,
  aiWetMix,
  onUpdateAiSettings,
  onDeleteAiVoice,
  recordingStatus,
  onStartRec,
  onStopRec,
  onPlayRec,
  onClearRec,
  onSaveRecWav,
  onAddRecToSoundboard,
  params,
  onUpdateParams,
  onSetPresetHotkey,
  onOpenSavePreset,
  onDeleteCustomPreset,
  selectedClip,
  isClipPlaying,
  engineRunning,
  allowOverlap,
  onToggleOverlap,
  onTriggerClip,
  onStopClip,
  onUpdateClip,
  onRemoveClip,
}) => {
  // Clean by default (just like Screenshot #1) — user clicks Tune or Record icon
  const [showTuneFx, setShowTuneFx] = useState(false);
  const [showRecorder, setShowRecorder] = useState(false);

  const formatRecTime = (ms: number) => {
    const clamped = Math.min(ms, 45_000);
    const totalSec = Math.floor(clamped / 1000);
    const min = String(Math.floor(totalSec / 60)).padStart(2, "0");
    const sec = String(totalSec % 60).padStart(2, "0");
    const cs = String(Math.floor((clamped % 1000) / 10)).padStart(2, "0");
    return `${min}:${sec},${cs}`;
  };

  const setField = <K extends keyof DspParams>(key: K, val: DspParams[K]) => {
    onUpdateParams({ ...params, [key]: val }, !activeAiVoice);
  };

  if (mode === "soundboard" && selectedClip) {
    return (
      <aside className="inspector">
        <div
          className="inspector-banner"
          style={{
            background: `linear-gradient(135deg, ${hexToRgba(selectedClip.color, 0.36)}, rgba(7, 8, 9, 0.4))`,
          }}
        >
          <div className="inspector-banner-scrim" />
          <div className="inspector-banner-actions">
            <button
              className="inspector-icon-btn"
              onClick={() => void onRemoveClip(selectedClip.id)}
              title="Delete sound clip"
            >
              <Trash2 size={14} />
            </button>
          </div>
        </div>

        <div className="inspector-header-meta">
          <div
            className="inspector-avatar"
            style={{
              background: hexToRgba(selectedClip.color, 0.28),
              color: selectedClip.color,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <Volume2 size={24} />
          </div>

          <input
            className="input-field"
            style={{ fontWeight: 700, fontSize: 14, marginBottom: 4 }}
            value={selectedClip.name}
            onChange={(e) =>
              void onUpdateClip({ ...selectedClip, name: e.target.value })
            }
          />
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
            <span style={{ fontSize: 12, color: "var(--text-secondary)" }}>Soundboard Clip</span>
            <HotkeyRecorder
              value={selectedClip.hotkey}
              placeholder="Add shortcut"
              onChange={(hk) => void onUpdateClip({ ...selectedClip, hotkey: hk })}
            />
          </div>
        </div>

        <div className="inspector-body">
          <BarSlider
            label="Volume"
            min={-24}
            max={12}
            step={0.5}
            value={selectedClip.volumeDb}
            display={`${Math.round(((selectedClip.volumeDb + 24) / 24) * 100)}`}
            onChange={(v) => void onUpdateClip({ ...selectedClip, volumeDb: v })}
          />

          <div className="bar-control">
            <div className="bar-control-head">
              <span>Playback</span>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                className="btn btn-accent"
                style={{ flex: 1 }}
                disabled={!selectedClip.loaded || !engineRunning}
                onClick={() => void onTriggerClip(selectedClip.id)}
              >
                <Play size={14} /> Play
              </button>
              <button
                className="btn btn-danger"
                disabled={!isClipPlaying}
                onClick={() => void onStopClip(selectedClip.id)}
              >
                <Square size={14} /> Stop
              </button>
            </div>
          </div>

          <div className="bar-control">
            <div className="bar-control-head" style={{ marginBottom: 0 }}>
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                <Layers size={14} /> Allow Overlap
              </span>
              <button
                type="button"
                className={`switch ${allowOverlap ? "on" : ""}`}
                onClick={() => void onToggleOverlap(!allowOverlap)}
              >
                <span className="switch-knob" />
              </button>
            </div>
          </div>

          <div className="bar-control">
            <div className="bar-control-head">
              <span>Pad Color</span>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              {PAD_COLORS.map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => void onUpdateClip({ ...selectedClip, color: c })}
                  style={{
                    width: 22,
                    height: 22,
                    borderRadius: "50%",
                    background: c,
                    border: selectedClip.color === c ? "2px solid #fff" : "2px solid transparent",
                    cursor: "pointer",
                  }}
                />
              ))}
            </div>
          </div>
        </div>
      </aside>
    );
  }

  const accent = activeAiVoice?.accent || activePreset?.accent || "#c8f53d";
  const bannerArt = activeAiVoice
    ? VOICE_ARTWORK[activeAiVoice.sourceId || ""]
    : activePreset
      ? VOICE_ARTWORK[activePreset.icon]
      : undefined;
  // Friendly 0..150 scale where 0 dB = 100 (matching Screenshot #1's "Voice Volume 100")
  const voiceVolumeDisplay = Math.round(((params.outputGainDb + 24) / 24) * 100);

  if (mode === "voice" && showRecorder) {
    const pct = Math.min(100, (recordingStatus.durationMs / 45_000) * 100);
    return (
      <aside className="inspector">
        <div
          className="inspector-banner"
          style={
            bannerArt
              ? { backgroundImage: `url(${bannerArt})` }
              : { background: `linear-gradient(135deg, ${hexToRgba(accent, 0.36)}, rgba(7, 8, 9, 0.55))` }
          }
        >
          <div className="inspector-banner-scrim" />
          <div className="inspector-banner-actions">
            <button
              className="inspector-icon-btn"
              onClick={() => {
                setShowRecorder(false);
                setShowTuneFx(true);
              }}
              title="Back to Voice Tuning"
            >
              <SlidersHorizontal size={14} />
            </button>
            <button
              className="inspector-icon-btn active"
              onClick={() => setShowRecorder(false)}
              title="Close Recorder"
            >
              <Disc size={14} />
            </button>
          </div>
        </div>

        <div className="inspector-body" style={{ paddingTop: 14 }}>
          <div style={{ fontWeight: 700, fontSize: 15, marginBottom: 14 }}>Recorder</div>

          <div
            style={{
              textAlign: "center",
              fontSize: 18,
              fontWeight: 700,
              fontFamily: "JetBrains Mono, monospace",
              marginBottom: 10,
            }}
          >
            {formatRecTime(recordingStatus.durationMs)}
          </div>

          {/* Live 45s timeline */}
          <div
            style={{
              position: "relative",
              height: 54,
              borderRadius: 10,
              background: "var(--bg-input)",
              border: "1px solid var(--border-subtle)",
              overflow: "hidden",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <div
              style={{
                position: "absolute",
                left: 0,
                top: 0,
                bottom: 0,
                width: `${pct}%`,
                background: hexToRgba(accent, 0.18),
                transition: "width 0.08s linear",
              }}
            />
            <div
              style={{
                width: "100%",
                height: 2,
                background: "repeating-linear-gradient(90deg, var(--text-muted) 0 2px, transparent 2px 5px)",
                opacity: 0.45,
              }}
            />
            <div
              style={{
                position: "absolute",
                left: `${Math.max(2, pct)}%`,
                top: 4,
                bottom: 4,
                width: 2,
                background: recordingStatus.recording ? "#ef4444" : "var(--accent)",
              }}
            />
          </div>
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              fontSize: 11,
              color: "var(--text-muted)",
              marginTop: 5,
              marginBottom: 16,
            }}
          >
            <span>00:00</span>
            <span>00:45</span>
          </div>

          {/* Record / Replay / Clear controls */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              gap: 14,
              marginBottom: 18,
            }}
          >
            <button
              type="button"
              className="btn"
              style={{ width: 40, height: 40, borderRadius: "50%", padding: 0, justifyContent: "center" }}
              disabled={!recordingStatus.hasRecording || recordingStatus.recording}
              onClick={() => void onClearRec()}
              title="Clear Recording"
            >
              <RotateCcw size={15} />
            </button>

            <button
              type="button"
              disabled={!engineRunning}
              onClick={() =>
                void (recordingStatus.recording ? onStopRec() : onStartRec())
              }
              title={recordingStatus.recording ? "Stop Recording" : "Start Recording"}
              style={{
                width: 56,
                height: 56,
                borderRadius: "50%",
                border: `3px solid ${recordingStatus.recording ? "#ef4444" : "var(--border-strong)"}`,
                background: recordingStatus.recording ? "#ef4444" : "#f8fafc",
                color: recordingStatus.recording ? "#fff" : "#090c04",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                cursor: engineRunning ? "pointer" : "not-allowed",
                opacity: engineRunning ? 1 : 0.45,
                boxShadow: recordingStatus.recording ? "0 0 18px rgba(239,68,68,0.5)" : undefined,
              }}
            >
              {recordingStatus.recording ? (
                <Square size={20} fill="currentColor" />
              ) : (
                <Circle size={20} fill="#ef4444" color="#ef4444" />
              )}
            </button>

            <button
              type="button"
              className="btn"
              style={{ width: 40, height: 40, borderRadius: "50%", padding: 0, justifyContent: "center" }}
              disabled={!recordingStatus.hasRecording || recordingStatus.recording}
              onClick={() => void onPlayRec()}
              title="Replay Recording"
            >
              <Play size={15} />
            </button>
          </div>

          {!engineRunning && (
            <div style={{ fontSize: 12, color: "var(--text-muted)", textAlign: "center", marginBottom: 12 }}>
              Turn the Audio Engine On (bottom dock) to record your changed voice.
            </div>
          )}

          {recordingStatus.hasRecording && !recordingStatus.recording && (
            <div style={{ display: "grid", gap: 8 }}>
              <button
                type="button"
                className="btn btn-accent"
                style={{ justifyContent: "center" }}
                onClick={() => void onAddRecToSoundboard()}
              >
                <Plus size={14} /> Add to Soundboard
              </button>
              <button
                type="button"
                className="btn"
                style={{ justifyContent: "center" }}
                onClick={() => void onSaveRecWav()}
              >
                <Download size={14} /> Save as WAV
              </button>
            </div>
          )}
        </div>
      </aside>
    );
  }

  if (mode === "voice" && activeAiVoice) {
    return (
      <aside className="inspector">
        <div
          className="inspector-banner"
          style={
            bannerArt
              ? { backgroundImage: `url(${bannerArt})` }
              : { background: `linear-gradient(135deg, ${hexToRgba(accent, 0.36)}, rgba(7, 8, 9, 0.55))` }
          }
        >
          <div className="inspector-banner-scrim" />
          <div className="inspector-banner-actions">
            <button
              className={`inspector-icon-btn ${showTuneFx ? "active" : ""}`}
              onClick={() => setShowTuneFx((s) => !s)}
              title={showTuneFx ? "Hide AI Engine Tuning" : "Tune AI Latency & GPU"}
            >
              <SlidersHorizontal size={14} />
            </button>
            <button
              className="inspector-icon-btn"
              onClick={() => setShowRecorder(true)}
              title="Record Voice Sample"
            >
              <Disc size={14} />
            </button>
            <button
              className="inspector-icon-btn"
              title="Remove AI voice"
              onClick={() => void onDeleteAiVoice(activeAiVoice.id)}
            >
              <Trash2 size={14} />
            </button>
          </div>
        </div>

        <div className="inspector-header-meta">
          <div className="inspector-avatar">
            <VoiceAvatar
              icon={activeAiVoice.sourceId || "sparkles"}
              name={activeAiVoice.name}
              size={58}
              accent={accent}
            />
          </div>

          <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }}>
            <div style={{ minWidth: 0 }}>
              <div
                style={{
                  fontWeight: 700,
                  fontSize: 15,
                  whiteSpace: "nowrap",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                }}
              >
                {activeAiVoice.name}
              </div>
              <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
                AI Voice
                {engineStatus.aiActive && engineStatus.aiLatencyMs > 0
                  ? ` · ${engineStatus.aiLatencyMs} ms`
                  : engineStatus.aiLoading
                    ? " · Loading..."
                    : ""}
              </div>
            </div>
          </div>
        </div>

        <div className="inspector-body">
          <BarSlider
            label="Voice Volume"
            min={-24}
            max={12}
            step={0.5}
            value={params.outputGainDb}
            display={`${voiceVolumeDisplay}`}
            onChange={(v) => setField("outputGainDb", v)}
          />

          <BarSlider
            label="Pitch Shift"
            min={-24}
            max={24}
            step={1}
            value={aiPitchShift}
            display={`${aiPitchShift >= 0 ? "+" : ""}${aiPitchShift.toFixed(0)} st`}
            onChange={(v) =>
              onUpdateAiSettings(v, aiChunkMs, aiUseDirectml, aiUseRmvpe, aiWetMix)
            }
          />

          {!showTuneFx && (
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5, marginTop: 10 }}>
              {activeAiVoice.description}
              <div style={{ marginTop: 10, fontSize: 11.5, color: "var(--text-muted)" }}>
                Click the <SlidersHorizontal size={11} style={{ verticalAlign: -2 }} /> icon above
                for blend, speed, GPU mode, and noise gate.
              </div>
            </div>
          )}

          {showTuneFx && (
            <div style={{ marginTop: 6 }}>
              <BarSlider
                label="Voice Blend"
                min={0}
                max={1}
                step={0.05}
                value={aiWetMix}
                display={`${Math.round(aiWetMix * 100)}%`}
                onChange={(v) =>
                  onUpdateAiSettings(aiPitchShift, aiChunkMs, aiUseDirectml, aiUseRmvpe, v)
                }
              />

              <BarSlider
                label="Responsiveness"
                min={120}
                max={360}
                step={20}
                value={aiChunkMs}
                display={`${aiChunkMs} ms`}
                onChange={(v) =>
                  onUpdateAiSettings(aiPitchShift, Math.round(v), aiUseDirectml, aiUseRmvpe, aiWetMix)
                }
              />

              <div className="bar-control">
                <div className="bar-control-head" style={{ marginBottom: 0 }}>
                  <span>Use Graphics Card (GPU)</span>
                  <button
                    type="button"
                    className={`switch ${aiUseDirectml ? "on" : ""}`}
                    onClick={() =>
                      onUpdateAiSettings(
                        aiPitchShift,
                        aiChunkMs,
                        !aiUseDirectml,
                        aiUseRmvpe,
                        aiWetMix
                      )
                    }
                  >
                    <span className="switch-knob" />
                  </button>
                </div>
              </div>

              {aiStatus.rmvpeReady && (
                <div className="bar-control">
                  <div className="bar-control-head" style={{ marginBottom: 0 }}>
                    <span>Studio Pitch Accuracy</span>
                    <button
                      type="button"
                      className={`switch ${aiUseRmvpe ? "on" : ""}`}
                      onClick={() =>
                        onUpdateAiSettings(
                          aiPitchShift,
                          aiChunkMs,
                          aiUseDirectml,
                          !aiUseRmvpe,
                          aiWetMix
                        )
                      }
                    >
                      <span className="switch-knob" />
                    </button>
                  </div>
                </div>
              )}

              <div className="bar-control">
                <div className="bar-control-head" style={{ marginBottom: params.noiseGateEnabled ? 8 : 0 }}>
                  <span>Noise Gate</span>
                  <button
                    type="button"
                    className={`switch ${params.noiseGateEnabled ? "on" : ""}`}
                    onClick={() => setField("noiseGateEnabled", !params.noiseGateEnabled)}
                  >
                    <span className="switch-knob" />
                  </button>
                </div>
                {params.noiseGateEnabled && (
                  <input
                    className="studio-range"
                    type="range"
                    min={-65}
                    max={-20}
                    step={1}
                    value={params.noiseGateThresholdDb}
                    onChange={(e) => setField("noiseGateThresholdDb", parseFloat(e.target.value))}
                  />
                )}
              </div>
            </div>
          )}
        </div>
      </aside>
    );
  }

  return (
    <aside className="inspector">
      <div
        className="inspector-banner"
        style={
          bannerArt
            ? { backgroundImage: `url(${bannerArt})` }
            : { background: `linear-gradient(135deg, ${hexToRgba(accent, 0.35)}, rgba(7,8,9,0.5))` }
        }
      >
        <div className="inspector-banner-scrim" />
        <div className="inspector-banner-actions">
          <button
            className={`inspector-icon-btn ${showTuneFx ? "active" : ""}`}
            onClick={() => setShowTuneFx((s) => !s)}
            title={showTuneFx ? "Hide Advanced FX Sliders" : "Tune Voice FX Parameters"}
          >
            <SlidersHorizontal size={14} />
          </button>
          <button
            className="inspector-icon-btn"
            onClick={() => setShowRecorder(true)}
            title="Record Voice Sample"
          >
            <Disc size={14} />
          </button>
          <button
            className="inspector-icon-btn"
            onClick={onOpenSavePreset}
            title="Save as custom voice"
          >
            <Plus size={15} />
          </button>
          {activePreset && !activePreset.isBuiltin && (
            <button
              className="inspector-icon-btn"
              title="Delete custom voice"
              onClick={() => void onDeleteCustomPreset(activePreset.id)}
            >
              <Trash2 size={14} />
            </button>
          )}
        </div>
      </div>

      <div className="inspector-header-meta">
        <div className="inspector-avatar">
          <VoiceAvatar
            icon={activePreset?.icon || "sparkles"}
            name={activePreset?.name || "Custom Mix"}
            size={58}
            accent={accent}
          />
        </div>

        <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: 8 }}>
          <div style={{ minWidth: 0 }}>
            <div
              style={{
                fontWeight: 700,
                fontSize: 15,
                whiteSpace: "nowrap",
                overflow: "hidden",
                textOverflow: "ellipsis",
              }}
            >
              {activePreset ? activePreset.name : "Custom Mix"}
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>
              by OpenVox
            </div>
          </div>

          {activePreset && (
            <HotkeyRecorder
              value={activePreset.hotkey}
              placeholder="Add shortcut"
              onChange={(hk) => void onSetPresetHotkey(activePreset.id, hk)}
            />
          )}
        </div>
      </div>

      <div className="inspector-body">
        {/* Clean default: just Voice Volume (Screenshot #1 style) */}
        <BarSlider
          label="Voice Volume"
          min={-24}
          max={12}
          step={0.5}
          value={params.outputGainDb}
          display={`${voiceVolumeDisplay}`}
          onChange={(v) => setField("outputGainDb", v)}
        />

        {!showTuneFx && activePreset && (
          <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5, marginTop: 10 }}>
            {activePreset.description}
            <div style={{ marginTop: 10, fontSize: 11.5, color: "var(--text-muted)" }}>
              Click the <SlidersHorizontal size={11} style={{ verticalAlign: -2 }} /> icon above to customize Pitch, Formant, Reverb, and Gate.
            </div>
          </div>
        )}

        {showTuneFx && (
          <div style={{ marginTop: 6 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 10 }}>
              <span style={{ fontSize: 11.5, fontWeight: 700, textTransform: "uppercase", letterSpacing: "0.05em", color: "var(--accent)" }}>
                Custom FX Lab
              </span>
              <button
                className="btn"
                style={{ padding: "4px 9px", fontSize: 11 }}
                onClick={() =>
                  onUpdateParams(
                    {
                      ...DEFAULT_DSP_PARAMS,
                      bypass: params.bypass,
                      micMuted: params.micMuted,
                      hearMyself: params.hearMyself,
                      monitorMicGainDb: params.monitorMicGainDb,
                      soundboardMicGainDb: params.soundboardMicGainDb,
                      soundboardMonitorGainDb: params.soundboardMonitorGainDb,
                    },
                    true
                  )
                }
              >
                <RotateCcw size={11} /> Reset Flat
              </button>
            </div>

            <BarSlider
              label="Pitch Shift"
              min={-12}
              max={12}
              step={0.1}
              value={params.pitchSemitones}
              display={`${params.pitchSemitones >= 0 ? "+" : ""}${params.pitchSemitones.toFixed(1)} st`}
              onChange={(v) => setField("pitchSemitones", v)}
            />
            <BarSlider
              label="Formant / Throat"
              min={-1}
              max={1}
              step={0.02}
              value={params.formantTilt}
              display={`${params.formantTilt >= 0 ? "+" : ""}${Math.round(params.formantTilt * 100)}%`}
              onChange={(v) => setField("formantTilt", v)}
            />
            <BarSlider
              label="Sub-Octave Bass"
              min={0}
              max={1}
              step={0.01}
              value={params.subOctaveMix}
              display={`${Math.round(params.subOctaveMix * 100)}%`}
              onChange={(v) => setField("subOctaveMix", v)}
            />
            <BarSlider
              label="Robot Ring Mod"
              min={0}
              max={1}
              step={0.01}
              value={params.robotMix}
              display={`${Math.round(params.robotMix * 100)}%`}
              onChange={(v) => setField("robotMix", v)}
            />
            <BarSlider
              label="Metallic Comb"
              min={0}
              max={1}
              step={0.01}
              value={params.combRobotMix}
              display={`${Math.round(params.combRobotMix * 100)}%`}
              onChange={(v) => setField("combRobotMix", v)}
            />
            <BarSlider
              label="Drive / Grit"
              min={0}
              max={1}
              step={0.01}
              value={params.driveAmount}
              display={`${Math.round(params.driveAmount * 100)}%`}
              onChange={(v) => setField("driveAmount", v)}
            />
            <BarSlider
              label="Bitcrush"
              min={0}
              max={1}
              step={0.01}
              value={params.bitcrushMix}
              display={`${Math.round(params.bitcrushMix * 100)}%`}
              onChange={(v) => setField("bitcrushMix", v)}
            />
            <div className="bar-control">
              <div className="bar-control-head" style={{ marginBottom: 0 }}>
                <span>Radio Bandpass</span>
                <button
                  type="button"
                  className={`switch ${params.radioFilterEnabled ? "on" : ""}`}
                  onClick={() => setField("radioFilterEnabled", !params.radioFilterEnabled)}
                >
                  <span className="switch-knob" />
                </button>
              </div>
            </div>
            <BarSlider
              label="Chorus"
              min={0}
              max={1}
              step={0.01}
              value={params.chorusMix}
              display={`${Math.round(params.chorusMix * 100)}%`}
              onChange={(v) => setField("chorusMix", v)}
            />
            <BarSlider
              label="Reverb"
              min={0}
              max={1}
              step={0.01}
              value={params.reverbMix}
              display={`${Math.round(params.reverbMix * 100)}%`}
              onChange={(v) => setField("reverbMix", v)}
            />
            <div className="bar-control">
              <div className="bar-control-head" style={{ marginBottom: params.noiseGateEnabled ? 8 : 0 }}>
                <span>Noise Gate</span>
                <button
                  type="button"
                  className={`switch ${params.noiseGateEnabled ? "on" : ""}`}
                  onClick={() => setField("noiseGateEnabled", !params.noiseGateEnabled)}
                >
                  <span className="switch-knob" />
                </button>
              </div>
              {params.noiseGateEnabled && (
                <>
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "var(--text-secondary)", marginBottom: 4 }}>
                    <span>Threshold</span>
                    <span className="bar-control-val">{Math.round(params.noiseGateThresholdDb)} dB</span>
                  </div>
                  <input
                    className="studio-range"
                    type="range"
                    min={-72}
                    max={-18}
                    step={1}
                    value={params.noiseGateThresholdDb}
                    onChange={(e) => setField("noiseGateThresholdDb", parseFloat(e.target.value))}
                  />
                </>
              )}
            </div>
            <BarSlider
              label="Mic Input Gain"
              min={-24}
              max={24}
              step={0.5}
              value={params.inputGainDb}
              display={`${params.inputGainDb >= 0 ? "+" : ""}${params.inputGainDb.toFixed(1)} dB`}
              onChange={(v) => setField("inputGainDb", v)}
            />
            <BarSlider
              label="Hear Myself Volume"
              min={-36}
              max={6}
              step={0.5}
              value={params.monitorMicGainDb}
              display={`${params.monitorMicGainDb.toFixed(1)} dB`}
              onChange={(v) => setField("monitorMicGainDb", v)}
            />
          </div>
        )}
      </div>
    </aside>
  );
};
