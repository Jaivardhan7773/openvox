import React, { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  AudioWaveform,
  ChevronDown,
  Coffee,
  Copy,
  Cpu,
  Disc3,
  Download,
  Ear,
  Mic,
  MicOff,
  Minus,
  Moon,
  Plus,
  Power,
  RefreshCw,
  Search,
  Settings,
  Sliders,
  Sun,
  Upload,
  Wand2,
  X,
} from "lucide-react";
import {
  AiDownloadProgress,
  AiRuntimeStatus,
  AiVoiceModelMeta,
  AudioDevicesList,
  BootstrapPayload,
  DEFAULT_DSP_PARAMS,
  DspParams,
  EngineStatus,
  RecordingStatus,
  SoundboardClipMeta,
  ThemeMode,
  VoicePreset,
} from "./types";
import { Soundboard } from "./components/Soundboard";
import { SettingsView } from "./components/SettingsView";
import { RightInspector } from "./components/RightInspector";
import { AiVoicesView } from "./components/AiVoicesView";
import { contrastInkForHex, hexToRgba, VoiceAvatar } from "./components/VoiceIcon";

type NavPage = "voicebox" | "aivoices" | "soundboard" | "settings";

const CATEGORIES = [
  "All",
  "AI",
  "Mics",
  "Human",
  "FPS",
  "Deep",
  "High-Pitched",
  "Sci-Fi",
  "Devices",
  "Horror",
  "Memes",
  "Custom",
];
const ACCENTS = ["#c8f53d", "#00e5ff", "#10b981", "#8b5cf6", "#f97316", "#f43f5e", "#eab308"];

export const App: React.FC = () => {
  const [page, setPage] = useState<NavPage>("voicebox");
  const [search, setSearch] = useState("");
  const [category, setCategory] = useState("All");

  const [devices, setDevices] = useState<AudioDevicesList>({ inputs: [], outputs: [] });
  const [scanningDevices, setScanningDevices] = useState(true);
  const [status, setStatus] = useState<EngineStatus>({
    running: false,
    inputDevice: null,
    virtualOutputDevice: null,
    monitorOutputDevice: null,
    sampleRate: 48000,
    inputLevel: 0,
    outputLevel: 0,
    gateOpen: true,
    activeClips: [],
    allowSoundboardOverlap: true,
    vbCableDetected: false,
    autoSwitchDefaultMic: true,
    defaultMicSwitched: false,
    error: null,
    aiActive: false,
    aiLoading: false,
    aiVoiceId: null,
    aiVoiceName: null,
    aiProvider: "Idle",
    aiLatencyMs: 0,
    aiError: null,
  });

  const [aiStatus, setAiStatus] = useState<AiRuntimeStatus>({
    runtimeReady: false,
    directmlDllPresent: false,
    vec768Ready: false,
    vec256Ready: false,
    rmvpeReady: false,
    aiDir: "",
    downloadActive: false,
    starterVoices: [],
  });
  const [aiVoices, setAiVoices] = useState<AiVoiceModelMeta[]>([]);
  const [activeAiVoiceId, setActiveAiVoiceId] = useState<string | null>(null);
  const [aiUseDirectml, setAiUseDirectml] = useState(true);
  const [aiPitchShift, setAiPitchShift] = useState(0);
  const [aiChunkMs, setAiChunkMs] = useState(240);
  const [aiUseRmvpe, setAiUseRmvpe] = useState(false);
  const [aiWetMix, setAiWetMix] = useState(1.0);
  const [aiDownloadProgress, setAiDownloadProgress] = useState<AiDownloadProgress | null>(null);
  const [downloadingAiId, setDownloadingAiId] = useState<string | null>(null);
  const [recordingStatus, setRecordingStatus] = useState<RecordingStatus>({
    recording: false,
    durationMs: 0,
    peakLevel: 0,
    hasRecording: false,
  });

  const [selectedInput, setSelectedInput] = useState("");
  const [selectedVirtual, setSelectedVirtual] = useState("");
  const [selectedMonitor, setSelectedMonitor] = useState("");

  const [presets, setPresets] = useState<VoicePreset[]>([]);
  const [activePresetId, setActivePresetId] = useState("builtin-clean-studio");
  const [params, setParams] = useState<DspParams>(DEFAULT_DSP_PARAMS);
  const [clips, setClips] = useState<SoundboardClipMeta[]>([]);
  const [selectedClipId, setSelectedClipId] = useState<string | null>(null);

  const [muteHotkey, setMuteHotkey] = useState<string | null>(null);
  const [bypassHotkey, setBypassHotkey] = useState<string | null>(null);
  const [stopAllHotkey, setStopAllHotkey] = useState<string | null>(null);

  const [themeMode, setThemeMode] = useState<ThemeMode>("obsidian");
  const [themeAccent, setThemeAccent] = useState("#c8f53d");
  const [compactGrid, setCompactGrid] = useState(false);
  const [minimizeToTray, setMinimizeToTray] = useState(true);

  const [bannerError, setBannerError] = useState<string | null>(null);
  const [vbCableNotice, setVbCableNotice] = useState<string | null>(null);
  const [installingVbCable, setInstallingVbCable] = useState(false);
  const [starting, setStarting] = useState(false);
  const [showRoutingModal, setShowRoutingModal] = useState(false);
  const [showDockMenu, setShowDockMenu] = useState(false);
  const [showSaveModal, setShowSaveModal] = useState(false);
  const [newName, setNewName] = useState("");
  const [newDesc, setNewDesc] = useState("");
  const [newAccent, setNewAccent] = useState(ACCENTS[0]);

  useEffect(() => {
    const root = document.documentElement;
    root.setAttribute("data-theme", themeMode);
    root.style.setProperty("--accent", themeAccent);
    root.style.setProperty("--accent-soft", hexToRgba(themeAccent, 0.16));
    root.style.setProperty("--accent-glow", hexToRgba(themeAccent, 0.42));
    root.style.setProperty("--accent-ink", contrastInkForHex(themeAccent));
  }, [themeMode, themeAccent]);

  const applyScannedDevices = useCallback(
    (
      list: AudioDevicesList,
      savedIn: string | null,
      savedVirt: string | null,
      savedMon: string | null
    ) => {
      setDevices(list);

      setSelectedInput((prev) => {
        if (prev && list.inputs.some((d) => d.id === prev)) return prev;
        if (savedIn && list.inputs.some((d) => d.id === savedIn)) return savedIn;
        const def = list.inputs.find((d) => d.isDefault);
        if (def && !def.isVirtual) return def.id;
        return (
          list.inputs.find((d) => !d.isVirtual)?.id ||
          def?.id ||
          list.inputs[0]?.id ||
          ""
        );
      });

      setSelectedVirtual((prev) => {
        if (prev && list.outputs.some((d) => d.id === prev)) return prev;
        if (savedVirt && list.outputs.some((d) => d.id === savedVirt)) return savedVirt;
        const vb = list.outputs.find(
          (d) =>
            d.name.toLowerCase().includes("vb-audio") ||
            d.name.toLowerCase().includes("cable input")
        );
        return vb?.id || "";
      });

      setSelectedMonitor((prev) => {
        if (prev && list.outputs.some((d) => d.id === prev)) return prev;
        if (savedMon && list.outputs.some((d) => d.id === savedMon)) return savedMon;
        return (
          list.outputs.find((d) => d.isDefault && !d.isVirtual)?.id ||
          list.outputs.find((d) => !d.isVirtual)?.id ||
          ""
        );
      });
    },
    []
  );

  useEffect(() => {
    let active = true;

    void invoke<BootstrapPayload>("get_bootstrap")
      .then((data) => {
        if (!active) return;
        setStatus(data.status);
        setPresets(data.presets);
        setActivePresetId(data.activePresetId);
        setParams(data.params);
        setClips(data.clips);
        setSelectedClipId((prev) => prev || data.clips[0]?.id || null);
        setMuteHotkey(data.muteHotkey);
        setBypassHotkey(data.bypassHotkey);
        setStopAllHotkey(data.stopAllHotkey);
        setThemeMode((data.themeMode as ThemeMode) || "obsidian");
        setThemeAccent(data.themeAccent || "#c8f53d");
        setCompactGrid(Boolean(data.compactGrid));
        setMinimizeToTray(data.minimizeToTray ?? true);
        setAiStatus(data.aiStatus);
        setAiVoices(data.aiVoices || []);
        setActiveAiVoiceId(data.activeAiVoiceId ?? null);
        setAiUseDirectml(data.aiUseDirectml ?? true);
        setAiPitchShift(data.aiPitchShift ?? 0);
        setAiChunkMs(data.aiChunkMs ?? 180);
        setAiUseRmvpe(data.aiUseRmvpe ?? false);
        setAiWetMix(data.aiWetMix ?? 1.0);

        setScanningDevices(true);
        void invoke<AudioDevicesList>("refresh_devices")
          .then((list) => {
            if (!active) return;
            applyScannedDevices(
              list,
              data.savedInputDevice,
              data.savedVirtualOutputDevice,
              data.savedMonitorOutputDevice
            );
          })
          .catch((err) => {
            if (active) setBannerError(String(err));
          })
          .finally(() => {
            if (active) setScanningDevices(false);
          });
      })
      .catch((err) => {
        if (active) {
          setBannerError(String(err));
          setScanningDevices(false);
        }
      });

    const unlistenPromise = listen("openvox-state-changed", () => {
      void invoke<BootstrapPayload>("get_bootstrap")
        .then((data) => {
          if (!active) return;
          setStatus(data.status);
          setActivePresetId(data.activePresetId);
          setParams(data.params);
          setAiStatus(data.aiStatus);
          setAiVoices(data.aiVoices || []);
          setActiveAiVoiceId(data.activeAiVoiceId ?? null);
        })
        .catch(() => {});
    });

    const unlistenDownloadPromise = listen<AiDownloadProgress>(
      "openvox-ai-download",
      (ev) => {
        if (!active) return;
        setAiDownloadProgress(ev.payload);
        if (ev.payload.done && !ev.payload.error) {
          void invoke<AiRuntimeStatus>("get_ai_status")
            .then((st) => {
              if (active) setAiStatus(st);
            })
            .catch(() => {});
        }
      }
    );

    return () => {
      active = false;
      void unlistenPromise.then((u) => u());
      void unlistenDownloadPromise.then((u) => u());
    };
  }, [applyScannedDevices]);

  useEffect(() => {
    let cancelled = false;
    let timerId: number | undefined;

    const tick = async () => {
      try {
        const st = await invoke<EngineStatus>("get_engine_status");
        if (!cancelled) setStatus(st);
      } catch {
        // ignore transient errors
      } finally {
        if (!cancelled) {
          timerId = window.setTimeout(() => void tick(), status.running ? 70 : 500);
        }
      }
    };

    timerId = window.setTimeout(() => void tick(), status.running ? 70 : 500);
    return () => {
      cancelled = true;
      if (timerId !== undefined) window.clearTimeout(timerId);
    };
  }, [status.running]);

  useEffect(() => {
    if (!recordingStatus.recording) return;
    const id = window.setInterval(() => {
      void invoke<RecordingStatus>("get_recording_status")
        .then((rs) => setRecordingStatus(rs))
        .catch(() => {});
    }, 80);
    return () => window.clearInterval(id);
  }, [recordingStatus.recording]);

  const handleToggleAutoDefaultMic = async (enabled: boolean) => {
    try {
      const st = await invoke<EngineStatus>("set_auto_switch_default_mic", { enabled });
      setStatus(st);
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleInstallVbCable = async () => {
    setInstallingVbCable(true);
    setBannerError(null);
    setVbCableNotice("Downloading & launching VB-Cable installer...");
    try {
      const msg = await invoke<string>("install_vb_cable");
      setVbCableNotice(msg);
    } catch (err) {
      setVbCableNotice(null);
      setBannerError(String(err));
    } finally {
      setInstallingVbCable(false);
    }
  };

  const handleRefreshDevices = async () => {
    setScanningDevices(true);
    try {
      const list = await invoke<AudioDevicesList>("refresh_devices");
      applyScannedDevices(list, selectedInput || null, selectedVirtual || null, selectedMonitor || null);
      setBannerError(null);
    } catch (err) {
      setBannerError(String(err));
    } finally {
      setScanningDevices(false);
    }
  };

  const handleToggleEngine = async () => {
    setBannerError(null);
    if (status.running) {
      const st = await invoke<EngineStatus>("stop_engine");
      setStatus(st);
      return;
    }

    setStarting(true);
    try {
      const st = await invoke<EngineStatus>("start_engine", {
        req: {
          inputDevice: selectedInput || null,
          virtualOutputDevice: selectedVirtual || null,
          monitorOutputDevice: selectedMonitor || null,
        },
      });
      setStatus(st);
    } catch (err) {
      setBannerError(String(err));
      setShowRoutingModal(true);
    } finally {
      setStarting(false);
    }
  };

  const handleApplyDeviceChange = (
    nextIn: string,
    nextVirt: string,
    nextMon: string
  ) => {
    setSelectedInput(nextIn);
    setSelectedVirtual(nextVirt);
    setSelectedMonitor(nextMon);
    if (!status.running) return;
    setStarting(true);
    setBannerError(null);
    void invoke<EngineStatus>("start_engine", {
      req: {
        inputDevice: nextIn || null,
        virtualOutputDevice: nextVirt || null,
        monitorOutputDevice: nextMon || null,
      },
    })
      .then((st) => setStatus(st))
      .catch((err) => setBannerError(String(err)))
      .finally(() => setStarting(false));
  };

  const pushParams = useCallback((next: DspParams, presetIdUpdate?: string) => {
    setParams(next);
    if (presetIdUpdate !== undefined) {
      setActivePresetId(presetIdUpdate);
    }
    void invoke("update_dsp_params", {
      params: next,
      activePresetId: presetIdUpdate ?? null,
    });
  }, []);

  const handleSelectPreset = (preset: VoicePreset) => {
    const merged: DspParams = {
      ...preset.params,
      micMuted: params.micMuted,
      hearMyself: params.hearMyself,
      bypass: params.bypass,
      monitorMicGainDb: params.monitorMicGainDb,
      soundboardMicGainDb: params.soundboardMicGainDb,
      soundboardMonitorGainDb: params.soundboardMonitorGainDb,
    };
    setActiveAiVoiceId(null);
    pushParams(merged, preset.id);
  };

  const handleInstallAiRuntime = async () => {
    setBannerError(null);
    setDownloadingAiId("runtime");
    try {
      const next = await invoke<AiRuntimeStatus>("install_ai_runtime");
      setAiStatus(next);
    } catch (err) {
      setBannerError(String(err));
    } finally {
      setDownloadingAiId(null);
    }
  };

  const handleDownloadAiBase = async (kind: "vec768" | "vec256" | "rmvpe") => {
    setBannerError(null);
    setDownloadingAiId(kind);
    try {
      const next = await invoke<AiRuntimeStatus>("download_ai_base_model", { kind });
      setAiStatus(next);
    } catch (err) {
      setBannerError(String(err));
    } finally {
      setDownloadingAiId(null);
    }
  };

  const handleDownloadStarterAiVoice = async (starterId: string) => {
    setBannerError(null);
    setDownloadingAiId(starterId);
    try {
      const [voicesList, nextStatus] = await invoke<[AiVoiceModelMeta[], AiRuntimeStatus]>(
        "download_starter_ai_voice",
        { starterId }
      );
      setAiVoices(voicesList);
      setAiStatus(nextStatus);
    } catch (err) {
      setBannerError(String(err));
    } finally {
      setDownloadingAiId(null);
    }
  };

  const handleImportAiOnnx = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "RVC ONNX Model", extensions: ["onnx"] }],
    });
    if (typeof selected === "string") {
      try {
        const list = await invoke<AiVoiceModelMeta[]>("import_ai_voice_onnx", {
          filePath: selected,
          customName: null,
        });
        setAiVoices(list);
        setBannerError(null);
      } catch (err) {
        setBannerError(String(err));
      }
    }
  };

  const handleSelectAiVoice = async (voiceId: string | null) => {
    setBannerError(null);
    setActiveAiVoiceId(voiceId);
    try {
      const [st, resolvedPitch] = await invoke<[EngineStatus, number]>("select_ai_voice", {
        voiceId,
      });
      setStatus(st);
      setAiPitchShift(resolvedPitch);
    } catch (err) {
      setActiveAiVoiceId(null);
      setBannerError(String(err));
    }
  };

  const handleDeleteAiVoice = async (voiceId: string) => {
    try {
      const [voicesList, nextStatus] = await invoke<[AiVoiceModelMeta[], AiRuntimeStatus]>(
        "delete_ai_voice",
        { voiceId }
      );
      setAiVoices(voicesList);
      setAiStatus(nextStatus);
      if (activeAiVoiceId === voiceId) {
        setActiveAiVoiceId(null);
      }
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleUpdateAiSettings = (
    pitchShift: number,
    chunkMs: number,
    useDirectml: boolean,
    useRmvpe: boolean,
    wetMix: number
  ) => {
    setAiPitchShift(pitchShift);
    setAiChunkMs(chunkMs);
    setAiUseDirectml(useDirectml);
    setAiUseRmvpe(useRmvpe);
    setAiWetMix(wetMix);
    void invoke<EngineStatus>("update_ai_settings", {
      pitchShift,
      chunkMs,
      useDirectml,
      useRmvpe,
      wetMix,
    })
      .then((st) => setStatus(st))
      .catch((err) => setBannerError(String(err)));
  };

  const handleChangePrefs = (
    mode: ThemeMode,
    accent: string,
    compact: boolean,
    tray: boolean
  ) => {
    setThemeMode(mode);
    setThemeAccent(accent);
    setCompactGrid(compact);
    setMinimizeToTray(tray);
    void invoke("set_theme_preferences", {
      themeMode: mode,
      themeAccent: accent,
      compactGrid: compact,
      minimizeToTray: tray,
    });
  };

  const toggleLightDark = () => {
    const isLight = themeMode === "light" || themeMode === "warm";
    handleChangePrefs(isLight ? "obsidian" : "light", themeAccent, compactGrid, minimizeToTray);
  };

  const handleSaveCustomPreset = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newName.trim()) return;
    const list = await invoke<VoicePreset[]>("save_custom_preset", {
      preset: {
        id: "",
        name: newName.trim(),
        category: "Custom",
        description: newDesc.trim() || "Custom user voice preset.",
        accent: newAccent,
        icon: "sparkles",
        isBuiltin: false,
        hotkey: null,
        params,
      },
    });
    setPresets(list);
    const created = list[list.length - 1];
    if (created) setActivePresetId(created.id);
    setNewName("");
    setNewDesc("");
    setShowSaveModal(false);
  };

  const handleDeleteCustomPreset = async (presetId: string) => {
    const list = await invoke<VoicePreset[]>("delete_custom_preset", { presetId });
    setPresets(list);
  };

  const handleSetPresetHotkey = async (presetId: string, hotkey: string | null) => {
    const [list, warnings] = await invoke<[VoicePreset[], string[]]>("set_preset_hotkey", {
      presetId,
      hotkey,
    });
    setPresets(list);
    setBannerError(warnings.length ? warnings.join(" • ") : null);
  };

  const handleImportPresets = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "OpenVox Preset JSON", extensions: ["json"] }],
    });
    if (typeof selected === "string") {
      try {
        const list = await invoke<VoicePreset[]>("import_presets_json", { filePath: selected });
        setPresets(list);
        setBannerError(null);
      } catch (err) {
        setBannerError(String(err));
      }
    }
  };

  const handleExportPresets = async () => {
    const target = await save({
      defaultPath: "openvox-custom-presets.json",
      filters: [{ name: "OpenVox Preset JSON", extensions: ["json"] }],
    });
    if (target) {
      try {
        await invoke("export_presets_json", { filePath: target });
        setBannerError(null);
      } catch (err) {
        setBannerError(String(err));
      }
    }
  };

  const handleAddClips = async (paths: string[]) => {
    try {
      const list = await invoke<SoundboardClipMeta[]>("add_soundboard_clips", { paths });
      setClips(list);
      if (list.length > 0 && !selectedClipId) setSelectedClipId(list[0].id);
      setBannerError(null);
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleUpdateClip = async (clip: SoundboardClipMeta) => {
    const [list, warnings] = await invoke<[SoundboardClipMeta[], string[]]>(
      "update_soundboard_clip",
      { clip }
    );
    setClips(list);
    setBannerError(warnings.length ? warnings.join(" • ") : null);
  };

  const handleRemoveClip = async (clipId: string) => {
    const list = await invoke<SoundboardClipMeta[]>("remove_soundboard_clip", { clipId });
    setClips(list);
    if (selectedClipId === clipId) {
      setSelectedClipId(list[0]?.id || null);
    }
  };

  const handleTriggerClip = async (clipId: string) => {
    try {
      const st = await invoke<EngineStatus>("trigger_soundboard_clip", { clipId });
      setStatus(st);
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleStopClip = async (clipId: string) => {
    const st = await invoke<EngineStatus>("stop_soundboard_clip", { clipId });
    setStatus(st);
  };

  const handleStopAll = async () => {
    const st = await invoke<EngineStatus>("stop_all_soundboard_clips");
    setStatus(st);
  };

  const handleToggleOverlap = async (allow: boolean) => {
    const st = await invoke<EngineStatus>("set_soundboard_overlap", { allow });
    setStatus(st);
  };

  const handleUpdateControlHotkeys = async (
    mute: string | null,
    bypass: string | null,
    stopAll: string | null
  ) => {
    setMuteHotkey(mute);
    setBypassHotkey(bypass);
    setStopAllHotkey(stopAll);
    const warnings = await invoke<string[]>("set_global_control_hotkeys", {
      muteHotkey: mute,
      bypassHotkey: bypass,
      stopAllHotkey: stopAll,
    });
    setBannerError(warnings.length ? warnings.join(" • ") : null);
  };

  const activePreset = useMemo(
    () => presets.find((p) => p.id === activePresetId) || null,
    [presets, activePresetId]
  );

  const activeAiVoice = useMemo(
    () => aiVoices.find((v) => v.id === activeAiVoiceId) || null,
    [aiVoices, activeAiVoiceId]
  );

  const selectedClip = useMemo(
    () => clips.find((c) => c.id === selectedClipId) || clips[0] || null,
    [clips, selectedClipId]
  );

  const handleStartRec = async () => {
    try {
      const rs = await invoke<RecordingStatus>("start_recording");
      setRecordingStatus(rs);
      setBannerError(null);
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleStopRec = async () => {
    const rs = await invoke<RecordingStatus>("stop_recording");
    setRecordingStatus(rs);
  };

  const handlePlayRec = async () => {
    try {
      await invoke("play_recording");
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const handleClearRec = async () => {
    const rs = await invoke<RecordingStatus>("clear_recording");
    setRecordingStatus(rs);
  };

  const handleSaveRecWav = async () => {
    const target = await save({
      defaultPath: "openvox-recording.wav",
      filters: [{ name: "WAV Audio", extensions: ["wav"] }],
    });
    if (target) {
      try {
        await invoke("save_recording_wav", { filePath: target });
      } catch (err) {
        setBannerError(String(err));
      }
    }
  };

  const handleAddRecToSoundboard = async () => {
    try {
      const list = await invoke<SoundboardClipMeta[]>("add_recording_to_soundboard", {
        clipName: activeAiVoice?.name || activePreset?.name || "Voice Clip",
      });
      setClips(list);
      setPage("soundboard");
    } catch (err) {
      setBannerError(String(err));
    }
  };

  const filteredPresets = useMemo(() => {
    const q = search.trim().toLowerCase();
    return presets.filter((p) => {
      if (category === "AI") return false;
      if (category === "Custom" && p.isBuiltin) return false;
      if (category !== "All" && category !== "Custom" && p.category !== category) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.description.toLowerCase().includes(q) ||
        p.category.toLowerCase().includes(q)
      );
    });
  }, [presets, category, search]);

  const filteredVoiceboxAi = useMemo(() => {
    if (category !== "All" && category !== "AI") return [];
    const q = search.trim().toLowerCase();
    return aiVoices.filter((v) => {
      if (!v.exists) return false;
      if (!q) return true;
      return v.name.toLowerCase().includes(q) || v.description.toLowerCase().includes(q);
    });
  }, [aiVoices, category, search]);

  const isLightTheme = themeMode === "light" || themeMode === "warm";
  const appWin = getCurrentWindow();

  return (
    <div className="app-frame">
      {/* Custom Frameless Titlebar (Screenshot #3 style) */}
      <header className="window-titlebar" data-tauri-drag-region>
        <div className="titlebar-left" data-tauri-drag-region>
          <div className="titlebar-brand" data-tauri-drag-region>
            <span className="titlebar-brand-icon">
              <AudioWaveform size={16} />
            </span>
            <span>OpenVox</span>
          </div>

          <div className="search-wrap" style={{ width: 250 }}>
            <Search size={14} />
            <input
              className="input-field"
              style={{ paddingLeft: 32, paddingTop: 5, paddingBottom: 5, fontSize: 12.5 }}
              placeholder={
                page === "soundboard"
                  ? "Search Soundboard"
                  : page === "aivoices"
                    ? "Search AI Voices"
                    : "Search OpenVox"
              }
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
        </div>

        <div className="titlebar-right" data-tauri-drag-region>
          {status.aiActive && (
            <button
              className="status-chip live"
              onClick={() => setPage("aivoices")}
              title="Active AI Voice"
            >
              <Cpu size={12} />
              {`AI · ${status.aiLatencyMs}ms`}
            </button>
          )}
          <button
            className={`status-chip ${status.running ? "live" : ""}`}
            style={
              status.running && !status.virtualOutputDevice
                ? { borderColor: "rgba(250, 204, 21, 0.55)", color: "#fde047" }
                : undefined
            }
            onClick={() => setShowRoutingModal(true)}
          >
            <Sliders size={12} />
            {status.running
              ? status.virtualOutputDevice
                ? `LIVE · ${Math.round(status.sampleRate / 1000)}kHz`
                : "Headphones Only · No Virtual Mic"
              : scanningDevices
                ? "Scanning..."
                : "Audio Devices"}
          </button>

          <button
            className="donate-cta"
            onClick={() =>
              void invoke("open_external_url", { url: "https://buymeacoffee.com/jayvardhan" })
            }
            title="Support OpenVox development on Buy Me a Coffee"
          >
            <Coffee size={13} /> DONATE
          </button>

          <div className="win-divider" />

          <div className="win-controls">
            <button
              type="button"
              className="win-btn"
              onClick={() => void appWin.minimize()}
              title="Minimize"
            >
              <Minus size={14} />
            </button>
            <button
              type="button"
              className="win-btn"
              onClick={() => void appWin.toggleMaximize()}
              title="Maximize / Restore"
            >
              <Copy size={12} />
            </button>
            <button
              type="button"
              className="win-btn close"
              onClick={() => void appWin.close()}
              title="Close (Minimize to Tray)"
            >
              <X size={14} />
            </button>
          </div>
        </div>
      </header>

      <div className={`studio-shell ${page === "settings" ? "no-inspector" : ""}`}>
      {/* Slim Left Navigation Rail */}
      <aside className="left-rail">
        <div className="rail-group">
          <button
            className={`rail-btn ${page === "voicebox" ? "active" : ""}`}
            onClick={() => setPage("voicebox")}
            title="Voicebox"
          >
            <Mic size={19} />
          </button>

          <button
            className={`rail-btn ${page === "aivoices" ? "active" : ""}`}
            onClick={() => setPage("aivoices")}
            title="AI Voices"
          >
            <Cpu size={19} />
            {(status.aiActive || status.aiLoading) && <span className="rail-dot" />}
          </button>

          <button
            className={`rail-btn ${page === "soundboard" ? "active" : ""}`}
            onClick={() => setPage("soundboard")}
            title="Soundboard"
          >
            <Disc3 size={19} />
            {status.activeClips.length > 0 && <span className="rail-dot" />}
          </button>

          <button
            className={`rail-btn ${page === "settings" ? "active" : ""}`}
            onClick={() => setPage("settings")}
            title="Settings, Audio & Themes"
          >
            <Settings size={19} />
          </button>
        </div>

        <div className="rail-group">
          <button
            className="rail-btn"
            onClick={toggleLightDark}
            title={isLightTheme ? "Switch to Dark Theme" : "Switch to Light Theme"}
          >
            {isLightTheme ? <Moon size={18} /> : <Sun size={18} />}
          </button>
        </div>
      </aside>

      {/* Main Content Stage */}
      <div className="center-column">

        {(bannerError || status.error || status.aiError) && (
          <div className="alert-toast">
            <span>{bannerError || status.error || status.aiError}</span>
            <button
              className="btn"
              style={{ padding: "3px 9px", fontSize: 11 }}
              onClick={() => setBannerError(null)}
            >
              Dismiss
            </button>
          </div>
        )}

        <main className="stage-scroll">
          {page === "voicebox" && (
            <div>
              <div className="hero-banner">
                <div>
                  <h2 className="hero-title">OpenVox Studio</h2>
                  <p className="hero-sub">
                    100% open source · zero locked voices · real-time WSOLA DSP + Soundboard.
                  </p>
                </div>
                <div style={{ display: "flex", gap: 8, flexShrink: 0 }}>
                  <button className="btn" onClick={() => void handleImportPresets()}>
                    <Upload size={14} /> Import
                  </button>
                  <button className="btn" onClick={() => void handleExportPresets()}>
                    <Download size={14} /> Export
                  </button>
                  <button className="btn btn-accent" onClick={() => setShowSaveModal(true)}>
                    <Plus size={14} /> Create Voice
                  </button>
                </div>
              </div>

              <div className="filter-bar">
                <div className="cat-pills">
                  {CATEGORIES.map((c) => (
                    <button
                      key={c}
                      className={`cat-pill ${category === c ? "active" : ""}`}
                      onClick={() => setCategory(c)}
                    >
                      {c}
                    </button>
                  ))}
                </div>
              </div>

              <div className={`voice-grid ${compactGrid ? "compact" : ""}`}>
                {filteredVoiceboxAi.map((voice) => {
                  const isActive = voice.id === activeAiVoiceId;
                  return (
                    <div
                      key={`vb-${voice.id}`}
                      className={`voice-tile ${isActive ? "active" : ""}`}
                      onClick={() => void handleSelectAiVoice(voice.id)}
                    >
                      <div className="voice-orb">
                        <VoiceAvatar
                          icon={voice.sourceId || "sparkles"}
                          name={voice.name}
                          size={compactGrid ? 72 : 86}
                          accent={voice.accent}
                        />
                        <span
                          className="hotkey-badge"
                          style={{
                            borderColor: isActive ? "var(--accent)" : undefined,
                            color: isActive ? "var(--accent)" : undefined,
                          }}
                        >
                          AI
                        </span>
                      </div>
                      <div className="voice-tile-name">{voice.name}</div>
                    </div>
                  );
                })}

                {filteredPresets.map((preset) => {
                  const isActive = !activeAiVoiceId && preset.id === activePresetId;
                  return (
                    <div
                      key={preset.id}
                      className={`voice-tile ${isActive ? "active" : ""}`}
                      onClick={() => handleSelectPreset(preset)}
                    >
                      <div className="voice-orb">
                        <VoiceAvatar
                          icon={preset.icon}
                          name={preset.name}
                          size={compactGrid ? 72 : 86}
                          accent={preset.accent}
                        />
                        {preset.hotkey && <span className="hotkey-badge">{preset.hotkey}</span>}
                      </div>
                      <div className="voice-tile-name">{preset.name}</div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {page === "aivoices" && (
            <AiVoicesView
              aiStatus={aiStatus}
              voices={aiVoices}
              activeAiVoiceId={activeAiVoiceId}
              engineStatus={status}
              downloadProgress={aiDownloadProgress}
              downloadingId={downloadingAiId}
              aiUseDirectml={aiUseDirectml}
              onToggleDirectml={(useDml) =>
                handleUpdateAiSettings(aiPitchShift, aiChunkMs, useDml, aiUseRmvpe, aiWetMix)
              }
              compactGrid={compactGrid}
              searchQuery={search}
              onInstallRuntime={handleInstallAiRuntime}
              onDownloadBaseModel={handleDownloadAiBase}
              onDownloadStarterVoice={handleDownloadStarterAiVoice}
              onImportOnnx={handleImportAiOnnx}
              onSelectVoice={handleSelectAiVoice}
              onDeleteVoice={handleDeleteAiVoice}
            />
          )}

          {page === "soundboard" && (
            <Soundboard
              clips={clips}
              selectedClipId={selectedClip?.id || null}
              activeClips={status.activeClips}
              allowOverlap={status.allowSoundboardOverlap}
              engineRunning={status.running}
              compactGrid={compactGrid}
              searchQuery={search}
              params={params}
              onSelectClip={(id) => setSelectedClipId(id)}
              onAddClips={handleAddClips}
              onTriggerClip={handleTriggerClip}
              onStopClip={handleStopClip}
              onStopAll={handleStopAll}
              onToggleOverlap={handleToggleOverlap}
              onUpdateMixGains={(sbMicDb, sbMonitorDb) =>
                pushParams({
                  ...params,
                  soundboardMicGainDb: sbMicDb,
                  soundboardMonitorGainDb: sbMonitorDb,
                })
              }
            />
          )}

          {page === "settings" && (
            <SettingsView
              devices={devices}
              scanningDevices={scanningDevices}
              status={status}
              selectedInput={selectedInput}
              selectedVirtual={selectedVirtual}
              selectedMonitor={selectedMonitor}
              onSelectInput={(v) => handleApplyDeviceChange(v, selectedVirtual, selectedMonitor)}
              onSelectVirtual={(v) => handleApplyDeviceChange(selectedInput, v, selectedMonitor)}
              onSelectMonitor={(v) => handleApplyDeviceChange(selectedInput, selectedVirtual, v)}
              onToggleAutoDefaultMic={handleToggleAutoDefaultMic}
              onInstallVbCable={handleInstallVbCable}
              installingVbCable={installingVbCable}
              vbCableNotice={vbCableNotice}
              onRefreshDevices={handleRefreshDevices}
              onToggleEngine={handleToggleEngine}
              startingEngine={starting}
              presets={presets}
              clips={clips}
              muteHotkey={muteHotkey}
              bypassHotkey={bypassHotkey}
              stopAllHotkey={stopAllHotkey}
              onUpdateControlHotkeys={handleUpdateControlHotkeys}
              themeMode={themeMode}
              themeAccent={themeAccent}
              compactGrid={compactGrid}
              minimizeToTray={minimizeToTray}
              onChangePrefs={handleChangePrefs}
            />
          )}
        </main>

        {/* Quick Mic / FX Popover above floating dock */}
        {showDockMenu && (
          <div
            style={{
              position: "absolute",
              bottom: 84,
              left: "50%",
              transform: "translateX(-50%)",
              background: "var(--bg-panel)",
              border: "1px solid var(--border-strong)",
              borderRadius: 14,
              padding: 10,
              display: "flex",
              gap: 8,
              alignItems: "center",
              boxShadow: "var(--shadow-dock)",
              zIndex: 35,
            }}
          >
            <button
              className={`btn ${!params.bypass ? "btn-accent" : ""}`}
              onClick={() => pushParams({ ...params, bypass: !params.bypass })}
            >
              <Wand2 size={14} /> {params.bypass ? "FX Off" : "FX On"}
            </button>
            <button
              className={`btn ${params.micMuted ? "btn-danger" : ""}`}
              onClick={() => pushParams({ ...params, micMuted: !params.micMuted })}
            >
              {params.micMuted ? <MicOff size={14} /> : <Mic size={14} />}
              {params.micMuted ? "Muted" : "Mic Live"}
            </button>
            <button
              className="btn"
              onClick={() => {
                setShowDockMenu(false);
                setShowRoutingModal(true);
              }}
            >
              <Sliders size={14} /> Devices
            </button>
          </div>
        )}

        {/* Minimalist Floating Bottom Dock (Screenshot #1 layout) */}
        <div className="floating-dock">
          <button
            className={`dock-btn ${status.running ? "on" : ""}`}
            disabled={starting}
            onClick={() => void handleToggleEngine()}
            title={status.running ? "Turn Audio Engine Off" : "Turn Audio Engine On"}
          >
            <Power size={18} />
          </button>

          <div
            className="dock-voice-pill"
            onClick={() => setPage(activeAiVoice ? "aivoices" : "voicebox")}
            title={`Active: ${activeAiVoice?.name || activePreset?.name || "Custom Mix"}`}
          >
            {activeAiVoice ? (
              <VoiceAvatar
                icon={activeAiVoice.sourceId || "sparkles"}
                name={activeAiVoice.name}
                size={48}
                accent={activeAiVoice.accent}
              />
            ) : (
              <VoiceAvatar
                icon={activePreset?.icon || "sparkles"}
                name={activePreset?.name || "Custom"}
                size={48}
                accent={activePreset?.accent || themeAccent}
              />
            )}
          </div>

          <button
            className={`dock-btn ${params.hearMyself ? "on" : ""}`}
            onClick={() => pushParams({ ...params, hearMyself: !params.hearMyself })}
            title={params.hearMyself ? "Turn Hear Myself Off" : "Turn Hear Myself On"}
          >
            <Ear size={18} />
          </button>

          <button
            className="dock-btn"
            style={{ width: 28, height: 32, borderRadius: 9 }}
            onClick={() => setShowDockMenu((m) => !m)}
            title="Mic Mute, FX Bypass & Devices"
          >
            <ChevronDown size={15} />
          </button>

          <button
            className={`dock-btn ${
              status.activeClips.length > 0 ? "danger" : "warn-ready"
            }`}
            onClick={() => void handleStopAll()}
            title="Stop All Soundboard Clips"
          >
            <AlertTriangle size={17} />
          </button>
        </div>
      </div>

      {/* Right Inspector */}
      {page !== "settings" && (
        <RightInspector
          mode={page === "soundboard" ? "soundboard" : "voice"}
          activePreset={activePreset}
          activeAiVoice={activeAiVoice}
          aiStatus={aiStatus}
          engineStatus={status}
          aiPitchShift={aiPitchShift}
          aiChunkMs={aiChunkMs}
          aiUseDirectml={aiUseDirectml}
          aiUseRmvpe={aiUseRmvpe}
          aiWetMix={aiWetMix}
          onUpdateAiSettings={handleUpdateAiSettings}
          onDeleteAiVoice={handleDeleteAiVoice}
          recordingStatus={recordingStatus}
          onStartRec={handleStartRec}
          onStopRec={handleStopRec}
          onPlayRec={handlePlayRec}
          onClearRec={handleClearRec}
          onSaveRecWav={handleSaveRecWav}
          onAddRecToSoundboard={handleAddRecToSoundboard}
          params={params}
          onUpdateParams={(next, clearMatch) =>
            pushParams(next, clearMatch && !activeAiVoice ? "custom-modified" : undefined)
          }
          onSetPresetHotkey={handleSetPresetHotkey}
          onOpenSavePreset={() => setShowSaveModal(true)}
          onDeleteCustomPreset={handleDeleteCustomPreset}
          selectedClip={selectedClip}
          isClipPlaying={Boolean(selectedClip && status.activeClips.includes(selectedClip.id))}
          engineRunning={status.running}
          allowOverlap={status.allowSoundboardOverlap}
          onToggleOverlap={handleToggleOverlap}
          onTriggerClip={handleTriggerClip}
          onStopClip={handleStopClip}
          onUpdateClip={handleUpdateClip}
          onRemoveClip={handleRemoveClip}
        />
      )}

      {/* Audio Routing Modal */}
      {showRoutingModal && (
        <div className="modal-backdrop" onClick={() => setShowRoutingModal(false)}>
          <div className="modal-box" onClick={(e) => e.stopPropagation()}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <strong style={{ fontSize: 16 }}>Audio Device Routing</strong>
              <button
                className="btn"
                style={{ padding: "5px 9px" }}
                disabled={scanningDevices}
                onClick={() => void handleRefreshDevices()}
              >
                <RefreshCw size={13} /> {scanningDevices ? "Scanning..." : "Refresh"}
              </button>
            </div>

            {!status.vbCableDetected && !selectedVirtual && (
              <div
                style={{
                  background: "rgba(250, 204, 21, 0.1)",
                  border: "1px solid rgba(250, 204, 21, 0.35)",
                  borderRadius: 10,
                  padding: "10px 12px",
                  fontSize: 12,
                  color: "#fde68a",
                  lineHeight: 1.5,
                  display: "flex",
                  flexDirection: "column",
                  gap: 8,
                }}
              >
                <div>
                  <strong>No Virtual Mic detected yet:</strong> Click below to install free{" "}
                  <strong>VB-Cable</strong> directly (approve Windows UAC → click{" "}
                  <em>Install Driver</em> → click <strong>Refresh</strong>). After that, OpenVox
                  auto-routes WhatsApp, Discord, and games.
                </div>
                {vbCableNotice && (
                  <div style={{ color: "var(--accent)", fontWeight: 600 }}>{vbCableNotice}</div>
                )}
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <button
                    type="button"
                    className="btn btn-accent"
                    style={{ fontSize: 11.5, padding: "5px 11px" }}
                    disabled={installingVbCable}
                    onClick={() => void handleInstallVbCable()}
                  >
                    <Download size={12} />{" "}
                    {installingVbCable ? "Launching Installer..." : "1-Click Install Virtual Mic (VB-Cable)"}
                  </button>
                  <button
                    type="button"
                    className="btn"
                    style={{ fontSize: 11.5, padding: "5px 10px" }}
                    disabled={scanningDevices}
                    onClick={() => void handleRefreshDevices()}
                  >
                    <RefreshCw size={12} /> Refresh &amp; Detect
                  </button>
                </div>
              </div>
            )}

            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>Microphone Input</div>
              <select
                className="select-field"
                value={selectedInput}
                disabled={starting}
                onChange={(e) =>
                  handleApplyDeviceChange(e.target.value, selectedVirtual, selectedMonitor)
                }
              >
                {devices.inputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} {d.isVirtual ? "[Virtual]" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>
                Virtual Mic Output (WhatsApp / Discord / Games)
              </div>
              <select
                className="select-field"
                value={selectedVirtual}
                disabled={starting}
                onChange={(e) =>
                  handleApplyDeviceChange(selectedInput, e.target.value, selectedMonitor)
                }
              >
                <option value="">None (Monitor Headphones Only)</option>
                {devices.outputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.isVirtual ? "★ " : ""}
                    {d.name} {d.isVirtual ? "[Virtual]" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <div style={{ fontSize: 12, fontWeight: 600, marginBottom: 4 }}>
                Headphone Monitor Output
              </div>
              <select
                className="select-field"
                value={selectedMonitor}
                disabled={starting}
                onChange={(e) =>
                  handleApplyDeviceChange(selectedInput, selectedVirtual, e.target.value)
                }
              >
                <option value="">None</option>
                {devices.outputs.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} {d.isDefault ? "(Default)" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: 12,
                padding: "8px 10px",
                borderRadius: 10,
                background: "var(--bg-card)",
                border: "1px solid var(--border-subtle)",
              }}
            >
              <div>
                <div style={{ fontSize: 12.5, fontWeight: 600 }}>
                  Auto-Set Virtual Mic as Windows Default Mic
                </div>
                <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                  {status.defaultMicSwitched
                    ? "Active: WhatsApp & Discord automatically receive your OpenVox voice"
                    : "Automatically switches WhatsApp/Discord when Engine is On & restores on Stop"}
                </div>
              </div>
              <button
                type="button"
                className={`switch ${status.autoSwitchDefaultMic ? "on" : ""}`}
                onClick={() => void handleToggleAutoDefaultMic(!status.autoSwitchDefaultMic)}
              >
                <span className="switch-knob" />
              </button>
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8, marginTop: 6 }}>
              <button className="btn" onClick={() => setShowRoutingModal(false)}>
                Close
              </button>
              <button
                className={`btn ${status.running ? "btn-danger" : "btn-accent"}`}
                disabled={starting}
                onClick={() => {
                  void handleToggleEngine().then(() => setShowRoutingModal(false));
                }}
              >
                {status.running ? "Stop Engine" : starting ? "Starting..." : "Start Engine"}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Save Custom Preset Modal */}
      {showSaveModal && (
        <div className="modal-backdrop" onClick={() => setShowSaveModal(false)}>
          <form
            className="modal-box"
            onClick={(e) => e.stopPropagation()}
            onSubmit={(e) => void handleSaveCustomPreset(e)}
          >
            <strong style={{ fontSize: 16 }}>Save Custom Voice Preset</strong>
            <input
              className="input-field"
              autoFocus
              required
              placeholder="Preset name (e.g. Dark Commander)"
              value={newName}
              onChange={(e) => setNewName(e.target.value)}
            />
            <input
              className="input-field"
              placeholder="Short description (optional)"
              value={newDesc}
              onChange={(e) => setNewDesc(e.target.value)}
            />
            <div style={{ display: "flex", gap: 8 }}>
              {ACCENTS.map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => setNewAccent(c)}
                  style={{
                    width: 24,
                    height: 24,
                    borderRadius: "50%",
                    background: c,
                    border: newAccent === c ? "2px solid #fff" : "2px solid transparent",
                    cursor: "pointer",
                  }}
                />
              ))}
            </div>
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button type="button" className="btn" onClick={() => setShowSaveModal(false)}>
                Cancel
              </button>
              <button type="submit" className="btn btn-accent">
                Save Voice
              </button>
            </div>
          </form>
        </div>
      )}
      </div>
    </div>
  );
};

export default App;
