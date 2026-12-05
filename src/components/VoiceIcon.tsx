import React from "react";
import {
  Bot,
  Flame,
  Gamepad2,
  Headphones,
  Megaphone,
  Mic,
  Radio,
  Rocket,
  Shield,
  Sparkles,
} from "lucide-react";

import cleanStudioImg from "../assets/voices/clean_studio.jpg";
import deepTitanImg from "../assets/voices/deep_titan.jpg";
import tinyHeliumImg from "../assets/voices/tiny_helium.jpg";
import cyberDroidImg from "../assets/voices/cyber_droid.jpg";
import tacticalRadioImg from "../assets/voices/tactical_radio.jpg";
import megaphoneImg from "../assets/voices/megaphone.jpg";
import abyssalDemonImg from "../assets/voices/abyssal_demon.jpg";
import retro8BitImg from "../assets/voices/retro_8bit.jpg";
import spaceCommsImg from "../assets/voices/space_comms.jpg";
import narratorImg from "../assets/voices/narrator.jpg";
import ariaStudioImg from "../assets/voices/aria_studio.jpg";
import lyraBrightImg from "../assets/voices/lyra_bright.jpg";
import novaVelvetImg from "../assets/voices/nova_velvet.jpg";
import kaelCharacterImg from "../assets/voices/kael_character.jpg";

export const VOICE_ARTWORK: Record<string, string> = {
  clean_studio: cleanStudioImg,
  deep_titan: deepTitanImg,
  tiny_helium: tinyHeliumImg,
  cyber_droid: cyberDroidImg,
  tactical_radio: tacticalRadioImg,
  megaphone: megaphoneImg,
  abyssal_demon: abyssalDemonImg,
  retro_8bit: retro8BitImg,
  space_comms: spaceCommsImg,
  narrator: narratorImg,
  "starter-woman-1": ariaStudioImg,
  "starter-woman-2": lyraBrightImg,
  "starter-woman-3": novaVelvetImg,
  "starter-rvc-full": kaelCharacterImg,
};

const ICON_MAP: Record<string, React.ComponentType<{ size?: number; strokeWidth?: number }>> = {
  mic: Mic,
  shield: Shield,
  sparkles: Sparkles,
  bot: Bot,
  radio: Radio,
  megaphone: Megaphone,
  flame: Flame,
  gamepad: Gamepad2,
  rocket: Rocket,
  headphones: Headphones,
  clean_studio: Mic,
  deep_titan: Shield,
  tiny_helium: Sparkles,
  cyber_droid: Bot,
  tactical_radio: Radio,
  abyssal_demon: Flame,
  retro_8bit: Gamepad2,
  space_comms: Rocket,
  narrator: Headphones,
};

export const VoiceIcon: React.FC<{
  name: string;
  size?: number;
  strokeWidth?: number;
}> = ({ name, size = 24, strokeWidth = 2 }) => {
  const Comp = ICON_MAP[name] || Mic;
  return <Comp size={size} strokeWidth={strokeWidth} />;
};

export const VoiceAvatar: React.FC<{
  icon: string;
  name: string;
  size?: number;
  accent?: string;
}> = ({ icon, name, size = 84, accent = "#c8f53d" }) => {
  const art = VOICE_ARTWORK[icon];
  if (art) {
    return (
      <img
        src={art}
        alt={name}
        draggable={false}
        style={{
          width: "100%",
          height: "100%",
          objectFit: "cover",
          borderRadius: "50%",
          display: "block",
        }}
      />
    );
  }
  return (
    <div
      style={{
        width: "100%",
        height: "100%",
        borderRadius: "50%",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        background: `radial-gradient(circle at 30% 25%, ${hexToRgba(accent, 0.45)}, ${hexToRgba(accent, 0.14)} 72%)`,
        color: accent,
      }}
    >
      <VoiceIcon name={icon} size={Math.round(size * 0.38)} />
    </div>
  );
};

export function hexToRgba(hex: string, alpha: number): string {
  const clean = hex.replace("#", "").trim();
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16);
    const g = parseInt(clean[1] + clean[1], 16);
    const b = parseInt(clean[2] + clean[2], 16);
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (!Number.isNaN(r) && !Number.isNaN(g) && !Number.isNaN(b)) {
      return `rgba(${r}, ${g}, ${b}, ${alpha})`;
    }
  }
  return `rgba(200, 245, 61, ${alpha})`;
}

export function contrastInkForHex(hex: string): string {
  const clean = hex.replace("#", "").trim();
  if (clean.length !== 6) return "#090c04";
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
  return luminance > 0.52 ? "#090c04" : "#ffffff";
}
