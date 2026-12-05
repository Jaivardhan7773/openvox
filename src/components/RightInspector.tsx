import React, { useState } from "react";
import {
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
  // Clean by default (just like Screenshot #1) — user clicks Tune icon to reveal full FX knobs
  const [showTuneFx, setShowTuneFx] = useState(false);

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
  const bannerArt = !activeAiVoice && activePreset ? VOICE_ARTWORK[activePreset.icon] : undefined;
  // Friendly 0..150 scale where 0 dB = 100 (matching Screenshot #1's "Voice Volume 100")
  const voiceVolumeDisplay = Math.round(((params.outputGainDb + 24) / 24) * 100);

  if (mode === "voice" && activeAiVoice) {
    const initials = activeAiVoice.name
      .split(/\s+/)
      .slice(0, 2)
      .map((w) => w[0]?.toUpperCase() || "")
      .join("");

    return (
      <aside className="inspector">
        <div
          className="inspector-banner"
          style={{
            background: `linear-gradient(135deg, ${hexToRgba(accent, 0.36)}, rgba(7, 8, 9, 0.55))`,
          }}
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
              title="Remove AI voice"
              onClick={() => void onDeleteAiVoice(activeAiVoice.id)}
            >
              <Trash2 size={14} />
            </button>
          </div>
        </div>

        <div className="inspector-header-meta">
          <div
            className="inspector-avatar"
            style={{
              background: `radial-gradient(circle at 30% 25%, ${hexToRgba(accent, 0.45)}, rgba(14,16,19,0.92))`,
              color: "#fff",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontWeight: 800,
              fontSize: 18,
            }}
          >
            {initials || "AI"}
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
