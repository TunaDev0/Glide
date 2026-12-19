import { MonitorIcon } from "./Icons";

interface DeviceAvatarProps {
  name: string;
  size?: number;
  tone?: "auto" | "local";
  dim?: boolean;
  className?: string;
}

/** Neutral device tile: a Mac glyph, not a colored avatar. */
export function DeviceAvatar({ name, size = 40, tone = "auto", dim = false, className = "" }: DeviceAvatarProps) {
  return (
    <span
      className={`device-tile ${tone === "local" ? "device-tile--local" : ""} ${dim ? "device-tile--dim" : ""} ${className}`}
      style={{ width: size, height: size }}
      aria-hidden="true"
      title={name}
    >
      <MonitorIcon size={Math.round(size * 0.52)} />
    </span>
  );
}
