import React, { useEffect, useState } from "react";
import { Keyboard, X } from "lucide-react";

interface HotkeyRecorderProps {
  value: string | null;
  onChange: (hotkey: string | null) => void;
  placeholder?: string;
}

function formatKeyEvent(e: KeyboardEvent): string | null {
  const code = e.code;
  // Ignore standalone modifier presses
  if (
    code === "ControlLeft" ||
    code === "ControlRight" ||
    code === "ShiftLeft" ||
    code === "ShiftRight" ||
    code === "AltLeft" ||
    code === "AltRight" ||
    code === "MetaLeft" ||
    code === "MetaRight"
  ) {
    return null;
  }

  let mainKey = "";
  if (code.startsWith("Key") && code.length === 4) {
    mainKey = code.slice(3);
  } else if (code.startsWith("Digit") && code.length === 6) {
    mainKey = code.slice(5);
  } else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) {
    mainKey = code;
  } else if (code.startsWith("Numpad")) {
    mainKey = code;
  } else if (code === "Space") {
    mainKey = "Space";
  } else if (code === "Tab" || code === "Enter" || code === "Backspace") {
    mainKey = code;
  } else if (code.startsWith("Arrow")) {
    mainKey = code;
  } else {
    return null;
  }

  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(mainKey);
  return parts.join("+");
}

export const HotkeyRecorder: React.FC<HotkeyRecorderProps> = ({
  value,
  onChange,
  placeholder = "Bind key",
}) => {
  const [recording, setRecording] = useState(false);

  useEffect(() => {
    if (!recording) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.code === "Escape") {
        setRecording(false);
        return;
      }
      const combo = formatKeyEvent(e);
      if (combo) {
        setRecording(false);
        onChange(combo);
      }
    };

    const handleBlur = () => setRecording(false);

    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("blur", handleBlur);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("blur", handleBlur);
    };
  }, [recording, onChange]);

  return (
    <div style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
      <button
        type="button"
        className={`hotkey-btn ${recording ? "recording" : ""}`}
        onClick={(e) => {
          e.stopPropagation();
          setRecording((r) => !r);
        }}
        title={recording ? "Press key combo or Esc to cancel" : "Click to assign global hotkey"}
      >
        <Keyboard size={12} />
        {recording ? "Press keys..." : value || placeholder}
      </button>
      {value && !recording && (
        <button
          type="button"
          className="hotkey-btn"
          style={{ padding: "4px 5px" }}
          title="Clear hotkey"
          onClick={(e) => {
            e.stopPropagation();
            onChange(null);
          }}
        >
          <X size={11} />
        </button>
      )}
    </div>
  );
};
