import React, { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Download,
  Headphones,
  Keyboard,
  Palette,
  RefreshCw,
  ShieldCheck,
  Sliders,
} from "lucide-react";
import {
  AudioDevicesList,
  EngineStatus,
  SoundboardClipMeta,
  ThemeMode,
  VoicePreset,
} from "../types";
import { HotkeyRecorder } from "./HotkeyRecorder";

interface SettingsViewProps {
  devices: AudioDevicesList;
  scanningDevices: boolean;
  status: EngineStatus;
  selectedInput: string;
  selectedVirtual: string;
  selectedMonitor: string;
  onSelectInput: (id: string) => void;
  onSelectVirtual: (id: string) => void;
  onSelectMonitor: (id: string) => void;
  onToggleAutoDefaultMic: (enabled: boolean) => Promise<void>;
  onInstallVbCable: () => Promise<void>;
  installingVbCable: boolean;
  vbCableNotice: string | null;
  onRefreshDevices: () => Promise<void>;
  onToggleEngine: () => Promise<void>;
  startingEngine: boolean;
  presets: VoicePreset[];
  clips: SoundboardClipMeta[];
  muteHotkey: string | null;
  bypassHotkey: string | null;
  stopAllHotkey: string | null;
  onUpdateControlHotkeys: (
    mute: string | null,
    bypass: string | null,
    stopAll: string | null
  ) => Promise<void>;
  themeMode: ThemeMode;
  themeAccent: string;
  compactGrid: boolean;
  minimizeToTray: boolean;
  onChangePrefs: (
    mode: ThemeMode,
    accent: string,
    compact: boolean,
    minimizeToTray: boolean
  ) => void;
}

type SettingsTab = "theme" | "audio" | "shortcuts" | "guide";

const THEME_MODES: Array<{
  id: ThemeMode;
  name: string;
  canvas: string;
  panel: string;
  text: string;
}> = [
  { id: "obsidian", name: "Obsidian Dark", canvas: "#070809", panel: "#131518", text: "#f8fafc" },
  { id: "midnight", name: "Midnight Indigo", canvas: "#080b14", panel: "#151e34", text: "#f8fafc" },
  { id: "light", name: "Crisp White", canvas: "#f4f5f7", panel: "#ffffff", text: "#0d0f12" },
  { id: "warm", name: "Warm Paper", canvas: "#f5f2eb", panel: "#ffffff", text: "#1a1816" },
];

const ACCENT_SWATCHES = [
  { name: "Acid Lime", hex: "#c8f53d" },
  { name: "Electric Cyan", hex: "#00e5ff" },
  { name: "Neon Mint", hex: "#10b981" },
  { name: "Hyper Violet", hex: "#8b5cf6" },
  { name: "Blaze Orange", hex: "#f97316" },
  { name: "Hot Rose", hex: "#f43f5e" },
  { name: "Solar Gold", hex: "#eab308" },
];

export const SettingsView: React.FC<SettingsViewProps> = ({
  devices,
  scanningDevices,
  status,
  selectedInput,
  selectedVirtual,
  selectedMonitor,
  onSelectInput,
  onSelectVirtual,
  onSelectMonitor,
  onToggleAutoDefaultMic,
  onInstallVbCable,
  installingVbCable,
  vbCableNotice,
  onRefreshDevices,
  onToggleEngine,
  startingEngine,
  presets,
  clips,
  muteHotkey,
  bypassHotkey,
  stopAllHotkey,
  onUpdateControlHotkeys,
  themeMode,
  themeAccent,
  compactGrid,
  minimizeToTray,
  onChangePrefs,
}) => {
  const [subTab, setSubTab] = useState<SettingsTab>("audio");
  const virtualOutputs = devices.outputs.filter((d) => d.isVirtual);

  return (
    <div style={{ maxWidth: 860 }}>
      <div className="settings-tabs">
        <button
          className={`cat-pill ${subTab === "audio" ? "active" : ""}`}
          onClick={() => setSubTab("audio")}
        >
          <Sliders size={13} style={{ marginRight: 5, verticalAlign: -2 }} />
          Audio &amp; System
        </button>
        <button
          className={`cat-pill ${subTab === "theme" ? "active" : ""}`}
          onClick={() => setSubTab("theme")}
        >
          <Palette size={13} style={{ marginRight: 5, verticalAlign: -2 }} />
          Theme &amp; Colors
        </button>
        <button
          className={`cat-pill ${subTab === "shortcuts" ? "active" : ""}`}
          onClick={() => setSubTab("shortcuts")}
        >
          <Keyboard size={13} style={{ marginRight: 5, verticalAlign: -2 }} />
          Shortcuts
        </button>
        <button
          className={`cat-pill ${subTab === "guide" ? "active" : ""}`}
          onClick={() => setSubTab("guide")}
        >
          <Headphones size={13} style={{ marginRight: 5, verticalAlign: -2 }} />
          Virtual Mic Setup
        </button>
      </div>

      {subTab === "audio" && (
        <div>
          <div className="settings-card">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
              <div>
                <div style={{ fontWeight: 700, fontSize: 15 }}>Audio Routing</div>
                <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                  {scanningDevices
                    ? "Scanning Windows WASAPI endpoints..."
                    : `${devices.inputs.length} inputs · ${devices.outputs.length} outputs detected`}
                </div>
              </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                className="btn"
                disabled={scanningDevices}
                onClick={() => void onRefreshDevices()}
              >
                <RefreshCw size={14} />
                {scanningDevices ? "Scanning..." : "Refresh Devices"}
              </button>
              <button
                className={`btn ${status.running ? "btn-danger" : "btn-accent"}`}
                disabled={startingEngine}
                onClick={() => void onToggleEngine()}
              >
                {status.running ? "Stop Engine" : startingEngine ? "Starting..." : "Start Engine"}
              </button>
            </div>
          </div>

          <div style={{ display: "grid", gap: 12 }}>
            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 5 }}>Microphone Input</div>
              <select
                className="select-field"
                value={selectedInput}
                disabled={startingEngine}
                onChange={(e) => onSelectInput(e.target.value)}
              >
                {devices.inputs.length === 0 && <option value="">Scanning inputs...</option>}
                {devices.inputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} ({d.sampleRate} Hz){d.isVirtual ? " [Virtual]" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 5 }}>
                Virtual Mic Output (For Discord / WhatsApp / Games)
              </div>
              <select
                className="select-field"
                value={selectedVirtual}
                disabled={startingEngine}
                onChange={(e) => onSelectVirtual(e.target.value)}
              >
                <option value="">None (Monitor Headphones Only)</option>
                {devices.outputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.isVirtual ? "★ " : ""}
                    {d.name} ({d.sampleRate} Hz) {d.isVirtual ? "[Virtual]" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 5 }}>
                Headphone Monitor Output (Hear Yourself &amp; Soundboard)
              </div>
              <select
                className="select-field"
                value={selectedMonitor}
                disabled={startingEngine}
                onChange={(e) => onSelectMonitor(e.target.value)}
              >
                  <option value="">None</option>
                  {devices.outputs.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name} ({d.sampleRate} Hz) {d.isDefault ? "(Default)" : ""}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          </div>

          <div className="settings-card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
            <div>
              <div style={{ fontWeight: 700, fontSize: 14 }}>Auto-Set Virtual Mic as Windows Default Mic</div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                When OpenVox starts (with VB-Cable selected), automatically route WhatsApp, Discord &amp; games through OpenVox and restore your real mic when stopped.
              </div>
            </div>
            <button
              type="button"
              className={`switch ${status.autoSwitchDefaultMic ? "on" : ""}`}
              onClick={() => void onToggleAutoDefaultMic(!status.autoSwitchDefaultMic)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="settings-card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 16 }}>
            <div>
              <div style={{ fontWeight: 700, fontSize: 14 }}>Minimize to System Tray on Close</div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                Keep OpenVox running in the taskbar hidden icons tray when closing the window. Right-click the tray icon to Quit.
              </div>
            </div>
            <button
              type="button"
              className={`switch ${minimizeToTray ? "on" : ""}`}
              onClick={() => onChangePrefs(themeMode, themeAccent, compactGrid, !minimizeToTray)}
            >
              <span className="switch-knob" />
            </button>
          </div>
        </div>
      )}

      {subTab === "theme" && (
        <div>
          <div className="settings-card">
            <div style={{ fontWeight: 700, fontSize: 15, marginBottom: 4 }}>Appearance</div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
              Choose your preferred app theme.
            </div>

            <div className="theme-grid">
              {THEME_MODES.map((m) => (
                <div
                  key={m.id}
                  className={`theme-swatch-card ${themeMode === m.id ? "active" : ""}`}
                  style={{ background: m.canvas, color: m.text }}
                  onClick={() => onChangePrefs(m.id, themeAccent, compactGrid, minimizeToTray)}
                >
                  <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
                    <span
                      style={{
                        width: 26,
                        height: 16,
                        borderRadius: 4,
                        background: m.panel,
                        border: "1px solid rgba(128,128,128,0.28)",
                      }}
                    />
                    <span
                      style={{
                        width: 14,
                        height: 14,
                        borderRadius: "50%",
                        background: themeAccent,
                      }}
                    />
                  </div>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>{m.name}</div>
                </div>
              ))}
            </div>
          </div>

          <div className="settings-card">
            <div style={{ fontWeight: 700, fontSize: 15, marginBottom: 4 }}>Accent Color</div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", marginBottom: 14 }}>
              Pick Acid Lime, Cyan, or any custom accent color.
            </div>

            <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
              {ACCENT_SWATCHES.map((sw) => (
                <button
                  key={sw.hex}
                  type="button"
                  title={sw.name}
                  onClick={() => onChangePrefs(themeMode, sw.hex, compactGrid, minimizeToTray)}
                  style={{
                    width: 34,
                    height: 34,
                    borderRadius: "50%",
                    background: sw.hex,
                    border:
                      themeAccent.toLowerCase() === sw.hex.toLowerCase()
                        ? "3px solid var(--text-primary)"
                        : "2px solid transparent",
                    cursor: "pointer",
                    boxShadow: `0 0 12px ${sw.hex}55`,
                  }}
                />
              ))}

              <label
                className="btn"
                style={{ display: "inline-flex", alignItems: "center", gap: 8, cursor: "pointer" }}
              >
                <input
                  type="color"
                  value={themeAccent}
                  onChange={(e) =>
                    onChangePrefs(themeMode, e.target.value, compactGrid, minimizeToTray)
                  }
                  style={{
                    width: 22,
                    height: 22,
                    border: "none",
                    background: "transparent",
                    padding: 0,
                    cursor: "pointer",
                  }}
                />
                <span>Custom ({themeAccent.toUpperCase()})</span>
              </label>
            </div>
          </div>

          <div className="settings-card" style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
            <div>
              <div style={{ fontWeight: 700, fontSize: 14 }}>Compact Voice &amp; Sound Grid</div>
              <div style={{ fontSize: 12.5, color: "var(--text-secondary)" }}>
                Fit more circular voice portraits and soundboard pads per row.
              </div>
            </div>
            <button
              type="button"
              className={`switch ${compactGrid ? "on" : ""}`}
              onClick={() => onChangePrefs(themeMode, themeAccent, !compactGrid, minimizeToTray)}
            >
              <span className="switch-knob" />
            </button>
          </div>
        </div>
      )}

      {subTab === "shortcuts" && (
        <div>
          <div className="settings-card">
            <div style={{ fontWeight: 700, fontSize: 15, marginBottom: 12 }}>Global System Hotkeys</div>
            <div style={{ display: "grid", gap: 10 }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13.5 }}>Toggle Mic Mute</div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>Works in-game and minimized to tray</div>
                </div>
                <HotkeyRecorder
                  value={muteHotkey}
                  onChange={(hk) => void onUpdateControlHotkeys(hk, bypassHotkey, stopAllHotkey)}
                />
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13.5 }}>Toggle Voice FX Bypass</div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>Switch cleanly between normal mic and FX</div>
                </div>
                <HotkeyRecorder
                  value={bypassHotkey}
                  onChange={(hk) => void onUpdateControlHotkeys(muteHotkey, hk, stopAllHotkey)}
                />
              </div>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <div>
                  <div style={{ fontWeight: 600, fontSize: 13.5 }}>Stop All Soundboard Clips</div>
                  <div style={{ fontSize: 12, color: "var(--text-secondary)" }}>Panic key to silence clips immediately</div>
                </div>
                <HotkeyRecorder
                  value={stopAllHotkey}
                  onChange={(hk) => void onUpdateControlHotkeys(muteHotkey, bypassHotkey, hk)}
                />
              </div>
            </div>
          </div>

          <div className="settings-card">
            <div style={{ fontWeight: 700, fontSize: 14, marginBottom: 8 }}>
              Voice &amp; Soundboard Bindings
            </div>
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", display: "grid", gap: 6 }}>
              {presets
                .filter((p) => p.hotkey)
                .map((p) => (
                  <div key={p.id} style={{ display: "flex", justifyContent: "space-between" }}>
                    <span>Voice: {p.name}</span>
                    <code>{p.hotkey}</code>
                  </div>
                ))}
              {clips
                .filter((c) => c.hotkey)
                .map((c) => (
                  <div key={c.id} style={{ display: "flex", justifyContent: "space-between" }}>
                    <span>Clip: {c.name}</span>
                    <code>{c.hotkey}</code>
                  </div>
                ))}
              {presets.every((p) => !p.hotkey) && clips.every((c) => !c.hotkey) && (
                <div style={{ color: "var(--text-muted)" }}>
                  No preset or clip shortcuts bound yet. Click any voice or pad and assign a shortcut in the right inspector.
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {subTab === "guide" && (
        <div>
          <div className="settings-card">
            <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 700, fontSize: 15, marginBottom: 8 }}>
              {status.vbCableDetected ? (
                <CheckCircle2 size={18} color="#22c55e" />
              ) : (
                <AlertTriangle size={18} color="#facc15" />
              )}
              {status.vbCableDetected
                ? "VB-Cable / Virtual Audio Cable Detected"
                : "Test Locally Now — or Install Free VB-Cable for Discord"}
            </div>
            <div style={{ fontSize: 13, color: "var(--text-secondary)", lineHeight: 1.6 }}>
              1. <strong>Local Headphone Test:</strong> Select your headphones (note: avoid Bluetooth HFP headset mic mode while listening over Bluetooth if audio sounds muffled—use your laptop Realtek Mic Array + wired/Bluetooth headphones!), press <strong>Power</strong> on the bottom dock, and toggle <strong>Hear Myself</strong>.<br />
              2. <strong>Discord / Game Routing:</strong> Install free <strong>VB-Cable</strong> (<code>vb-audio.com/Cable</code>) on Windows. Select <code>CABLE Input</code> as Virtual Mic Output in OpenVox, then pick <code>CABLE Output</code> as your Microphone in Discord.<br />
              3. <strong>Tip:</strong> Disable Discord’s Krisp/Noise Suppression if it filters out soundboard clips or deep FX.
            </div>
            {!status.vbCableDetected && (
              <div style={{ marginTop: 12, display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
                <button
                  className="btn btn-accent"
                  disabled={installingVbCable}
                  onClick={() => void onInstallVbCable()}
                >
                  <Download size={14} />
                  {installingVbCable ? "Launching Installer..." : "1-Click Install Virtual Mic (VB-Cable)"}
                </button>
                {vbCableNotice && (
                  <span style={{ fontSize: 12, color: "var(--accent)", fontWeight: 600 }}>
                    {vbCableNotice}
                  </span>
                )}
              </div>
            )}
            {virtualOutputs.length > 0 && (
              <div style={{ marginTop: 10, fontSize: 12, color: "var(--text-secondary)" }}>
                Detected virtual outputs: {virtualOutputs.map((v) => v.name).join(", ")}
              </div>
            )}
          </div>

          <div className="settings-card" style={{ display: "flex", gap: 10, alignItems: "flex-start" }}>
            <ShieldCheck size={18} color="var(--accent)" style={{ flexShrink: 0, marginTop: 2 }} />
            <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
              <strong>OpenVox is 100% open source (GPL-3.0):</strong> No pro paywalls, no account logins, no locked voice slots, and all presets &amp; clips stay locally on your PC.
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
