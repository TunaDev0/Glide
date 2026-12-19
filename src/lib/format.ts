/** Formatting helpers shared by the Italian and English UI. */

import { translate, type Lang } from "./i18n";

export function formatResolution(width: number, height: number): string {
  return `${Math.round(width)} × ${Math.round(height)}`;
}

/** Resolution string, or null when the size is unknown (older peers). */
export function screenSize(
  width: number | null | undefined,
  height: number | null | undefined,
): string | null {
  if (!width || !height || width <= 0 || height <= 0) return null;
  return formatResolution(width, height);
}

export function hasScreenSize(
  width: number | null | undefined,
  height: number | null | undefined,
): boolean {
  return screenSize(width, height) !== null;
}

export function thisDeviceLabel(platform: string | undefined, lang: Lang): string {
  return translate(lang, platform === "windows" ? "device.thisPc" : "device.thisMac");
}

export function otherDeviceLabel(platform: string | undefined, lang: Lang): string {
  return translate(lang, platform === "windows" ? "device.otherPc" : "device.otherMac");
}

export function shortDeviceId(deviceId: string): string {
  if (deviceId.length <= 12) return deviceId;
  return `${deviceId.slice(0, 6)}…${deviceId.slice(-4)}`;
}

export function initials(name: string): string {
  const words = name
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "M";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return (words[0][0] + words[words.length - 1][0]).toUpperCase();
}

export function roleLabel(role: string, lang: Lang = "it"): string {
  return translate(lang, role === "controlled" ? "format.roleControlled" : "format.roleController");
}

export function formatDuration(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const minutes = Math.floor(safe / 60);
  const seconds = safe % 60;
  if (minutes === 0) return `${seconds}s`;
  return `${minutes}m ${String(seconds).padStart(2, "0")}s`;
}

export function formatCountdown(remainingMs: number): string {
  const total = Math.max(0, Math.ceil(remainingMs / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function codeDigits(code: string): string[] {
  const clean = code.replace(/\D/g, "").slice(0, 6).padEnd(6, "•");
  return clean.split("");
}

export function sideWord(side: "left" | "right", lang: Lang = "it"): string {
  return translate(lang, side === "left" ? "format.sideLeft" : "format.sideRight");
}

/** Which edge of the local Mac leads to the peer, given the arrangement order. */
export function localExitSide(order: ("local" | "remote")[]): "left" | "right" {
  const localIndex = order.indexOf("local");
  const remoteIndex = order.indexOf("remote");
  return remoteIndex > localIndex ? "right" : "left";
}

export function modelLabel(model: string): string {
  if (!model || model === "Mac") return "Mac";
  // "MacBookPro18,3" → "MacBook Pro"; "Mac14,2" → "Mac"; iMac21,1 → "iMac"
  if (model.startsWith("MacBookPro")) return "MacBook Pro";
  if (model.startsWith("MacBookAir")) return "MacBook Air";
  if (model.startsWith("MacBook")) return "MacBook";
  if (model.startsWith("iMac")) return "iMac";
  if (model.startsWith("Macmini")) return "Mac mini";
  if (model.startsWith("MacStudio")) return "Mac Studio";
  if (model.startsWith("MacPro")) return "Mac Pro";
  if (/^Mac\d/.test(model)) return "Mac";
  return model;
}

export function splitCode(code: string): [string, string] {
  const clean = code.replace(/\D/g, "").padStart(6, "0").slice(0, 6);
  return [clean.slice(0, 3), clean.slice(3)];
}
