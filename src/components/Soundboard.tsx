import React from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Layers, Play, Plus, Square, Volume2 } from "lucide-react";
import { DspParams, SoundboardClipMeta } from "../types";
import { hexToRgba } from "./VoiceIcon";

interface SoundboardProps {
  clips: SoundboardClipMeta[];
  selectedClipId: string | null;
  activeClips: string[];
  allowOverlap: boolean;
  engineRunning: boolean;
  compactGrid: boolean;
  searchQuery: string;
  params: DspParams;
  onSelectClip: (clipId: string) => void;
  onAddClips: (paths: string[]) => Promise<void>;
  onTriggerClip: (clipId: string) => Promise<void>;
  onStopClip: (clipId: string) => Promise<void>;
  onStopAll: () => Promise<void>;
  onToggleOverlap: (allow: boolean) => Promise<void>;
  onUpdateMixGains: (sbMicDb: number, sbMonitorDb: number) => void;
}

function formatDuration(ms: number): string {
  const sec = ms / 1000;
  if (sec < 60) return `${sec.toFixed(1)}s`;
  const m = Math.floor(sec / 60);
  const s = Math.floor(sec % 60);
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export const Soundboard: React.FC<SoundboardProps> = ({
  clips,
  selectedClipId,
  activeClips,
  allowOverlap,
  engineRunning,
  compactGrid,
  searchQuery,
  params,
  onSelectClip,
  onAddClips,
  onTriggerClip,
  onStopClip,
  onStopAll,
  onToggleOverlap,
  onUpdateMixGains,
}) => {
  const handleBrowseFiles = async () => {
    const selected = await open({
      multiple: true,
      filters: [{ name: "Audio Clips", extensions: ["wav", "mp3", "ogg", "flac"] }],
    });
    if (Array.isArray(selected) && selected.length > 0) {
      await onAddClips(selected);
    } else if (typeof selected === "string") {
      await onAddClips([selected]);
    }
  };

  const q = searchQuery.trim().toLowerCase();
  const filtered = q
    ? clips.filter((c) => c.name.toLowerCase().includes(q))
    : clips;

  return (
    <div>
      <div className="filter-bar">
        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
          <button className="btn btn-accent" onClick={() => void handleBrowseFiles()}>
            <Plus size={15} /> Add Audio Clips
          </button>
          <button
            className="btn btn-danger"
            disabled={activeClips.length === 0}
            onClick={() => void onStopAll()}
          >
            <Square size={14} /> Stop All ({activeClips.length})
          </button>
          <button
            className="btn"
            onClick={() => void onToggleOverlap(!allowOverlap)}
            style={
              allowOverlap
                ? { borderColor: "var(--accent)", color: "var(--accent)" }
                : undefined
            }
          >
            <Layers size={14} /> {allowOverlap ? "Overlap: ON" : "Cut Previous"}
          </button>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: 16, flexWrap: "wrap" }}>
          <div style={{ width: 155 }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "var(--text-secondary)", marginBottom: 4 }}>
              <span>To Mic</span>
              <span>{params.soundboardMicGainDb.toFixed(0)} dB</span>
            </div>
            <input
              className="studio-range"
              type="range"
              min={-36}
              max={12}
              step={1}
              value={params.soundboardMicGainDb}
              onChange={(e) =>
                onUpdateMixGains(parseFloat(e.target.value), params.soundboardMonitorGainDb)
              }
            />
          </div>

          <div style={{ width: 155 }}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11, color: "var(--text-secondary)", marginBottom: 4 }}>
              <span>To Headphones</span>
              <span>{params.soundboardMonitorGainDb.toFixed(0)} dB</span>
            </div>
            <input
              className="studio-range"
              type="range"
              min={-36}
              max={12}
              step={1}
              value={params.soundboardMonitorGainDb}
              onChange={(e) =>
                onUpdateMixGains(params.soundboardMicGainDb, parseFloat(e.target.value))
              }
            />
          </div>
        </div>
      </div>

      {!engineRunning && (
        <div
          className="settings-card"
          style={{
            padding: "11px 14px",
            marginBottom: 16,
            borderColor: "rgba(245, 158, 11, 0.45)",
            background: "rgba(245, 158, 11, 0.08)",
            fontSize: 12.5,
          }}
        >
          Engine is currently paused. Click the <strong>Power</strong> button on the bottom dock to start audio and trigger soundboard pads.
        </div>
      )}

      {filtered.length === 0 ? (
        <div className="settings-card" style={{ textAlign: "center", padding: 36 }}>
          <Volume2 size={32} color="var(--text-muted)" />
          <div style={{ fontWeight: 700, marginTop: 10 }}>No Sound Clips</div>
          <div style={{ fontSize: 13, color: "var(--text-secondary)", margin: "4px 0 14px" }}>
            Import any .wav, .mp3, .ogg, or .flac clips with zero slot limits.
          </div>
          <button className="btn btn-accent" onClick={() => void handleBrowseFiles()}>
            <Plus size={14} /> Add Audio Clips
          </button>
        </div>
      ) : (
        <div className={`pad-grid ${compactGrid ? "compact" : ""}`}>
          {filtered.map((clip) => {
            const isPlaying = activeClips.includes(clip.id);
            const isSelected = selectedClipId === clip.id;
            return (
              <div
                key={clip.id}
                className={`sb-pad ${isSelected ? "selected" : ""} ${isPlaying ? "playing" : ""}`}
                style={{ "--pad-color": clip.color } as React.CSSProperties}
                onClick={() => {
                  onSelectClip(clip.id);
                  if (!clip.loaded || !engineRunning) return;
                  if (isPlaying) {
                    void onStopClip(clip.id);
                  } else {
                    void onTriggerClip(clip.id);
                  }
                }}
              >
                <div
                  className="sb-pad-circle"
                  style={{
                    background: isPlaying ? clip.color : hexToRgba(clip.color, 0.2),
                    color: isPlaying ? "#081018" : clip.color,
                    border: `1px solid ${hexToRgba(clip.color, 0.45)}`,
                  }}
                >
                  {isPlaying ? <Square size={20} /> : <Play size={22} />}
                </div>

                <div style={{ width: "100%" }}>
                  <div
                    style={{
                      fontWeight: 700,
                      fontSize: 13,
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {clip.name}
                  </div>
                  <div style={{ fontSize: 11, color: "var(--text-secondary)", marginTop: 2 }}>
                    {clip.loaded ? formatDuration(clip.durationMs) : clip.error || "Error"}
                  </div>
                </div>

                {clip.hotkey && (
                  <span className="hotkey-badge" style={{ position: "static" }}>
                    {clip.hotkey}
                  </span>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
};
