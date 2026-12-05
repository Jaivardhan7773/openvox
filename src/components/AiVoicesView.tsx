import React, { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  CheckCircle2,
  Cpu,
  Download,
  ExternalLink,
  FolderUp,
  Globe,
  Loader2,
  PowerOff,
  SlidersHorizontal,
  Sparkles,
  Trash2,
} from "lucide-react";
import {
  AiDownloadProgress,
  AiRuntimeStatus,
  AiVoiceModelMeta,
  EngineStatus,
} from "../types";
import { hexToRgba, VoiceAvatar } from "./VoiceIcon";

interface AiVoicesViewProps {
  aiStatus: AiRuntimeStatus;
  voices: AiVoiceModelMeta[];
  activeAiVoiceId: string | null;
  engineStatus: EngineStatus;
  downloadProgress: AiDownloadProgress | null;
  downloadingId: string | null;
  aiUseDirectml: boolean;
  onToggleDirectml: (useDirectml: boolean) => void;
  compactGrid: boolean;
  searchQuery: string;
  onInstallRuntime: () => Promise<void>;
  onDownloadBaseModel: (kind: "vec768" | "vec256" | "rmvpe") => Promise<void>;
  onDownloadStarterVoice: (starterId: string) => Promise<void>;
  onImportOnnx: () => Promise<void>;
  onSelectVoice: (voiceId: string | null) => Promise<void>;
  onDeleteVoice: (voiceId: string) => Promise<void>;
}

const AI_CATEGORIES = ["All", "Female", "Character", "Custom AI"];

function formatMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const AiVoicesView: React.FC<AiVoicesViewProps> = ({
  aiStatus,
  voices,
  activeAiVoiceId,
  engineStatus,
  downloadProgress,
  downloadingId,
  aiUseDirectml,
  onToggleDirectml,
  compactGrid,
  searchQuery,
  onInstallRuntime,
  onDownloadBaseModel,
  onDownloadStarterVoice,
  onImportOnnx,
  onSelectVoice,
  onDeleteVoice,
}) => {
  const [cat, setCat] = useState("All");
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [showModelSources, setShowModelSources] = useState(false);

  const coreReady = aiStatus.runtimeReady && aiStatus.vec768Ready;
  const isBusy =
    downloadingId !== null ||
    aiStatus.downloadActive ||
    (downloadProgress !== null && !downloadProgress.done);

  const filteredVoices = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return voices.filter((v) => {
      const catMatch = cat === "All" || v.category === cat;
      const qMatch =
        !q ||
        v.name.toLowerCase().includes(q) ||
        v.description.toLowerCase().includes(q);
      return catMatch && qMatch;
    });
  }, [voices, cat, searchQuery]);

  const unaddedStarters = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return aiStatus.starterVoices.filter((s) => {
      const qMatch =
        !q ||
        s.name.toLowerCase().includes(q) ||
        s.description.toLowerCase().includes(q);
      return !s.installed && qMatch;
    });
  }, [aiStatus.starterVoices, searchQuery]);

  const orbSize = compactGrid ? 72 : 86;

  return (
    <div>
      <div className="hero-banner">
        <div>
          <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
            <h2 className="hero-title">AI Voices</h2>
            <span
              className={`status-chip ${coreReady ? "live" : ""}`}
              style={{ fontSize: 11, padding: "2px 9px" }}
            >
              <Sparkles size={11} />
              {engineStatus.aiActive
                ? `Active · ${engineStatus.aiLatencyMs} ms`
                : coreReady
                  ? aiUseDirectml
                    ? "Ready (GPU Mode)"
                    : "Ready (CPU · 0% GPU)"
                  : "Setup Needed"}
            </span>
          </div>
          <p className="hero-sub">
            Realistic voice transformation running locally on your PC — switch between{" "}
            <strong>CPU Mode (0% GPU)</strong> and <strong>GPU Mode</strong> anytime, or import
            any <code>.onnx</code> voice.
          </p>
        </div>

        <div style={{ display: "flex", gap: 8, flexShrink: 0, flexWrap: "wrap" }}>
          {activeAiVoiceId && (
            <button className="btn" onClick={() => void onSelectVoice(null)}>
              <PowerOff size={14} /> Turn Off AI
            </button>
          )}
          <button
            className={`btn ${!aiUseDirectml ? "btn-accent" : ""}`}
            onClick={() => onToggleDirectml(!aiUseDirectml)}
            title="Switch between CPU-only (0% GPU) and Graphics Card (DirectML)"
          >
            <Cpu size={14} /> {aiUseDirectml ? "GPU Mode" : "CPU Mode (0% GPU)"}
          </button>
          <button className="btn" onClick={() => setShowModelSources((s) => !s)}>
            <Globe size={14} /> Find Voices
          </button>
          <button className="btn" onClick={() => setShowAdvanced((s) => !s)}>
            <SlidersHorizontal size={14} /> Advanced
          </button>
          <button className="btn btn-accent" onClick={() => void onImportOnnx()}>
            <FolderUp size={14} /> Add Custom Voice
          </button>
        </div>
      </div>

      {/* Live download progress bar */}
      {isBusy && downloadProgress && (
        <div
          className="settings-card"
          style={{
            borderColor: "var(--accent)",
            padding: "14px 16px",
            marginBottom: 14,
          }}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 10,
              marginBottom: 8,
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 600, fontSize: 13 }}>
              <Loader2 size={15} className="spin" style={{ color: "var(--accent)" }} />
              <span>{downloadProgress.label}</span>
              <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>
                ({downloadProgress.stage})
              </span>
            </div>
            <span style={{ fontSize: 12, color: "var(--text-secondary)", fontFamily: "monospace" }}>
              {formatMb(downloadProgress.downloadedBytes)}
              {downloadProgress.totalBytes
                ? ` / ${formatMb(downloadProgress.totalBytes)}`
                : ""}
            </span>
          </div>
          <div
            style={{
              height: 6,
              borderRadius: 999,
              background: "var(--bg-input)",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                width: `${Math.round((downloadProgress.progress || 0.04) * 100)}%`,
                height: "100%",
                background: "var(--accent)",
                transition: "width 0.14s ease",
              }}
            />
          </div>
        </div>
      )}

      {/* Simple one-click setup banner only when missing */}
      {!coreReady && (
        <div className="settings-card" style={{ marginBottom: 16 }}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              gap: 16,
              flexWrap: "wrap",
            }}
          >
            <div style={{ maxWidth: 540 }}>
              <div style={{ fontWeight: 700, fontSize: 14.5, marginBottom: 4 }}>
                Install Neural Voice Pack (~420 MB one-time download)
              </div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
                Downloads the local voice engine once so AI voices run privately on your PC without an account or internet connection.
              </div>
            </div>

            <button
              className="btn btn-accent"
              disabled={isBusy}
              onClick={() => void onInstallRuntime()}
            >
              {downloadingId === "runtime" ? (
                <Loader2 size={14} className="spin" />
              ) : (
                <Download size={14} />
              )}
              {downloadingId === "runtime" ? "Installing..." : "Install Now"}
            </button>
          </div>
        </div>
      )}

      {/* Public Model Hubs & Import Guide */}
      {showModelSources && (
        <div className="settings-card" style={{ marginBottom: 16 }}>
          <div style={{ fontWeight: 700, fontSize: 14, marginBottom: 6 }}>
            Where to Download Free AI Voices &amp; How to Import
          </div>
          <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.55, marginBottom: 12 }}>
            1. Download any <strong>RVC v1 or v2 <code>.onnx</code></strong> voice file from the public model libraries below (both CPU Mode and GPU Mode run the same <code>.onnx</code> models).<br />
            2. Click <strong>Add Custom Voice</strong> above and pick the downloaded <code>.onnx</code> file — OpenVox auto-detects its sample rate and settings.
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              className="btn"
              style={{ fontSize: 12 }}
              onClick={() =>
                void invoke("open_external_url", {
                  url: "https://huggingface.co/models?search=rvc+onnx",
                })
              }
            >
              <ExternalLink size={13} /> Hugging Face RVC ONNX
            </button>
            <button
              className="btn"
              style={{ fontSize: 12 }}
              onClick={() =>
                void invoke("open_external_url", {
                  url: "https://huggingface.co/ozada/onnx_rvc/tree/main",
                })
              }
            >
              <ExternalLink size={13} /> ozada/onnx_rvc (MIT)
            </button>
            <button
              className="btn"
              style={{ fontSize: 12 }}
              onClick={() =>
                void invoke("open_external_url", {
                  url: "https://voice-models.com/",
                })
              }
            >
              <ExternalLink size={13} /> Voice-Models.com
            </button>
          </div>
        </div>
      )}

      {/* Optional Advanced drawer (hidden by default so UI stays clean) */}
      {showAdvanced && (
        <div className="settings-card" style={{ marginBottom: 16 }}>
          <div style={{ fontWeight: 700, fontSize: 13.5, marginBottom: 6 }}>
            Optional Engine Packs &amp; Installed Files
          </div>
          <div style={{ fontSize: 12, color: "var(--text-secondary)", marginBottom: 10 }}>
            Local cache: <code>{aiStatus.aiDir}</code>
          </div>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
            <button
              className="btn"
              style={{ fontSize: 12 }}
              disabled={isBusy || aiStatus.vec256Ready}
              onClick={() => void onDownloadBaseModel("vec256")}
            >
              {downloadingId === "vec256" ? (
                <Loader2 size={13} className="spin" />
              ) : aiStatus.vec256Ready ? (
                <CheckCircle2 size={13} style={{ color: "var(--accent)" }} />
              ) : (
                <Download size={13} />
              )}
              {aiStatus.vec256Ready ? "Legacy v1 Support Ready" : "Add Legacy v1 Support (280 MB)"}
            </button>

            <button
              className="btn"
              style={{ fontSize: 12 }}
              disabled={isBusy || aiStatus.rmvpeReady}
              onClick={() => void onDownloadBaseModel("rmvpe")}
            >
              {downloadingId === "rmvpe" ? (
                <Loader2 size={13} className="spin" />
              ) : aiStatus.rmvpeReady ? (
                <CheckCircle2 size={13} style={{ color: "var(--accent)" }} />
              ) : (
                <Download size={13} />
              )}
              {aiStatus.rmvpeReady ? "Studio Pitch Tracker Ready" : "Add Studio Pitch Tracker (345 MB)"}
            </button>
          </div>

          {voices.length > 0 && (
            <div style={{ display: "flex", flexWrap: "wrap", gap: 8, marginTop: 12, paddingTop: 12, borderTop: "1px solid var(--border-subtle)" }}>
              {voices.map((v) => (
                <div
                  key={`chip-${v.id}`}
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 8,
                    background: "var(--bg-input)",
                    border: "1px solid var(--border-subtle)",
                    borderRadius: 9,
                    padding: "5px 10px",
                    fontSize: 12,
                  }}
                >
                  <Cpu size={12} />
                  <span>{v.name}</span>
                  <button
                    type="button"
                    onClick={() => void onDeleteVoice(v.id)}
                    title={`Remove ${v.name}`}
                    style={{
                      background: "transparent",
                      border: "none",
                      color: "var(--text-muted)",
                      cursor: "pointer",
                      display: "inline-flex",
                      padding: 2,
                    }}
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Voice Filter Pills */}
      <div className="filter-bar" style={{ marginBottom: 12 }}>
        <div className="cat-pills">
          {AI_CATEGORIES.map((c) => (
            <button
              key={c}
              className={`cat-pill ${cat === c ? "active" : ""}`}
              onClick={() => setCat(c)}
            >
              {c}
            </button>
          ))}
        </div>
      </div>

      {/* Clean Circular Voice Orbs with Character Artwork */}
      <div className={`voice-grid ${compactGrid ? "compact" : ""}`}>
        <div
          className={`voice-tile ${!activeAiVoiceId ? "active" : ""}`}
          onClick={() => void onSelectVoice(null)}
        >
          <div
            className="voice-orb"
            style={{
              width: orbSize,
              height: orbSize,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              background: "var(--bg-card)",
              color: !activeAiVoiceId ? "var(--accent)" : "var(--text-secondary)",
            }}
          >
            <PowerOff size={26} />
          </div>
          <div className="voice-tile-name">Standard Voices</div>
        </div>

        {filteredVoices.map((voice) => {
          const isActive = voice.id === activeAiVoiceId;
          const isLoading = isActive && engineStatus.aiLoading;

          return (
            <div
              key={voice.id}
              className={`voice-tile ${isActive ? "active" : ""}`}
              onClick={() => void onSelectVoice(voice.id)}
            >
              <div
                className="voice-orb"
                style={{
                  width: orbSize,
                  height: orbSize,
                  opacity: voice.exists ? 1 : 0.45,
                }}
              >
                {isLoading ? (
                  <div
                    style={{
                      width: "100%",
                      height: "100%",
                      borderRadius: "50%",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "center",
                      background: "var(--bg-panel)",
                    }}
                  >
                    <Loader2 size={24} className="spin" style={{ color: "var(--accent)" }} />
                  </div>
                ) : (
                  <VoiceAvatar
                    icon={voice.sourceId || "sparkles"}
                    name={voice.name}
                    size={orbSize}
                    accent={voice.accent}
                  />
                )}
              </div>

              <div className="voice-tile-name">{voice.name}</div>
            </div>
          );
        })}
      </div>

      {/* Starter Personas */}
      {unaddedStarters.length > 0 && (
        <div style={{ marginTop: 26 }}>
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              marginBottom: 10,
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 7, fontWeight: 700, fontSize: 13.5 }}>
              <Sparkles size={15} style={{ color: "var(--accent)" }} />
              Free AI Voice Personas
            </div>
            <span style={{ fontSize: 11.5, color: "var(--text-muted)" }}>
              Works in both CPU (0% GPU) &amp; GPU mode
            </span>
          </div>

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))",
              gap: 12,
            }}
          >
            {unaddedStarters.map((opt) => {
              const thisDownloading = downloadingId === opt.id;
              return (
                <div
                  key={opt.id}
                  className="settings-card"
                  style={{
                    marginBottom: 0,
                    padding: 14,
                    display: "flex",
                    flexDirection: "column",
                    justifyContent: "space-between",
                    gap: 10,
                  }}
                >
                  <div style={{ display: "flex", gap: 11, alignItems: "flex-start" }}>
                    <div
                      style={{
                        width: 44,
                        height: 44,
                        borderRadius: "50%",
                        overflow: "hidden",
                        flexShrink: 0,
                        border: `1.5px solid ${hexToRgba(opt.accent, 0.6)}`,
                      }}
                    >
                      <VoiceAvatar
                        icon={opt.id}
                        name={opt.name}
                        size={44}
                        accent={opt.accent}
                      />
                    </div>
                    <div style={{ minWidth: 0, flex: 1 }}>
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "space-between",
                          gap: 6,
                          marginBottom: 3,
                        }}
                      >
                        <strong style={{ fontSize: 13.5 }}>{opt.name}</strong>
                        <span
                          style={{
                            fontSize: 10.5,
                            padding: "2px 7px",
                            borderRadius: 999,
                            background: hexToRgba(opt.accent, 0.16),
                            color: opt.accent,
                            fontWeight: 600,
                          }}
                        >
                          {opt.category}
                        </span>
                      </div>
                      <div style={{ fontSize: 12, color: "var(--text-secondary)", lineHeight: 1.45 }}>
                        {opt.description}
                      </div>
                    </div>
                  </div>

                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 8,
                      paddingTop: 8,
                      borderTop: "1px solid var(--border-subtle)",
                    }}
                  >
                    <span style={{ fontSize: 11, color: "var(--text-muted)" }}>
                      ~{opt.approxMb} MB
                    </span>
                    <button
                      className="btn btn-accent"
                      style={{ padding: "5px 11px", fontSize: 12 }}
                      disabled={isBusy}
                      onClick={() => void onDownloadStarterVoice(opt.id)}
                    >
                      {thisDownloading ? (
                        <Loader2 size={12} className="spin" />
                      ) : (
                        <Download size={12} />
                      )}
                      {thisDownloading ? "Downloading..." : "Add Voice"}
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
};
