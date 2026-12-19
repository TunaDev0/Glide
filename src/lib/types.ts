/** Mirror of src-tauri/src/snapshot.rs. Keep in sync. */

import { translate, type Lang } from "./i18n";

export type SessionRole = "controller" | "controlled";
export type PermissionKey = "accessibility" | "inputMonitoring" | "postEvents";
export type NoticeTone = "success" | "info" | "warning" | "error";
export type Platform = "macos" | "windows" | string;

export interface Permissions {
  accessibility: boolean;
  inputMonitoring: boolean;
  postEvents: boolean;
}

export interface DeviceSummary {
  deviceId: string;
  name: string;
  model: string;
  platform: Platform;
}

export interface MonitorView {
  id: number;
  x: number;
  y: number;
  width: number;
  height: number;
  pixelWidth: number;
  pixelHeight: number;
  primary: boolean;
}

export interface SelfInfo extends DeviceSummary {
  screenWidth: number;
  screenHeight: number;
  /** Every attached display; absent in Glide 1.1.x and older snapshots. */
  monitors?: MonitorView[];
  permissions: Permissions;
}

export interface DiscoveredDevice {
  deviceId: string;
  name: string;
  model: string;
  platform: Platform;
  paired: boolean;
  lastSeenAt: number;
  /** Optional for compatibility with Glide 1.0.0 snapshots. */
  screenWidth?: number;
  screenHeight?: number;
  monitors?: MonitorView[];
}

export interface ReconnectInfo {
  attempt: number;
  maxAttempts: number;
  retryAt: number;
}

export interface PairedDeviceView {
  deviceId: string;
  name: string;
  model: string;
  platform: Platform;
  pairedAt: number;
  lastSeenAt: number | null;
  reachable: boolean;
  connected: boolean;
  permissions: Permissions | null;
  reconnect: ReconnectInfo | null;
  /** Optional for compatibility with Glide 1.0.0 snapshots. */
  screenWidth?: number;
  screenHeight?: number;
  monitors?: MonitorView[];
  /** False until this computer allows the peer to control it. Absent on older snapshots. */
  allowControl?: boolean;
}

export interface LayoutDeviceView {
  deviceId: string;
  name: string;
  platform: Platform;
  x: number;
  y: number;
  isSelf: boolean;
  connected: boolean;
  /** Optional for compatibility with Glide 1.0.0 snapshots. */
  screenWidth?: number;
  screenHeight?: number;
  monitors?: MonitorView[];
}

export interface SettingsView {
  deviceName: string;
  clipboardSync: boolean;
  launchAtLogin: boolean;
  gesturesEnabled: boolean;
  /** "system", "it" or "en"; absent in Glide 1.0.0 snapshots. */
  language?: string;
}

export interface PairingInvite {
  inviteId: string;
  code: string;
  role: "host" | "guest" | string;
  peer: DeviceSummary;
  createdAt: number;
  expiresAt: number;
  localDecision: "pending" | "confirmed" | "rejected" | string;
  peerConfirmed: boolean;
}

export interface SessionInfo {
  sessionId: string;
  role: SessionRole;
  peer: DeviceSummary;
  insidePeer: boolean;
  connectedAt: number;
  streamStartedAt: number | null;
  pausedAt: number | null;
  quality: string;
  inputActive: boolean;
  reconnect: ReconnectInfo | null;
}

export interface Notice {
  id: string;
  tone: NoticeTone;
  /** Italian fallback text; older backends only send this. */
  message: string;
  timeoutMs: number | null;
  /** Localization key added in Glide 1.1.0. */
  key?: string | null;
  params?: string[];
}

export interface GlideError {
  code: string;
  message: string;
}

export type Phase =
  | { kind: "loading" }
  | { kind: "searching"; devices: DiscoveredDevice[]; scanning: boolean }
  | { kind: "pairing"; invite: PairingInvite }
  | { kind: "permissions"; missing: string[]; resume: string }
  | { kind: "ready" }
  | { kind: "remote"; session: SessionInfo }
  | { kind: "paused"; session: SessionInfo }
  | { kind: "reconnecting"; peers: PairedDeviceView[] }
  | { kind: "error"; error: GlideError; canRetry: boolean };

export interface Snapshot {
  schemaVersion: number;
  revision: number;
  phase: Phase;
  self: SelfInfo;
  settings: SettingsView;
  devices: PairedDeviceView[];
  layout: LayoutDeviceView[];
  pending: string[];
  notice: Notice | null;
  version: string;
  updatedAt: number;
}

export interface SettingsPatch {
  deviceName?: string;
  clipboardSync?: boolean;
  launchAtLogin?: boolean;
  gesturesEnabled?: boolean;
  language?: string;
}

/** System settings panes; labels and descriptions live in i18n dictionaries. */
export const PERMISSION_META: Record<PermissionKey, { pane: string }> = {
  accessibility: { pane: "accessibility" },
  inputMonitoring: { pane: "input" },
  postEvents: { pane: "post" },
};

export const PERMISSION_ORDER: PermissionKey[] = [
  "accessibility",
  "inputMonitoring",
  "postEvents",
];

export function missingPermissionKeys(permissions: Permissions): PermissionKey[] {
  return PERMISSION_ORDER.filter((key) => !permissions[key]);
}

export function allPermissionsGranted(permissions: Permissions): boolean {
  return missingPermissionKeys(permissions).length === 0;
}

export function isWindows(platform: Platform): boolean {
  return platform === "windows";
}

export function platformLabel(platform: Platform): string {
  return isWindows(platform) ? "Windows" : "macOS";
}

/** Direction from one tile to another, matching glide-core `direction_to`. */
export function directionBetween(dx: number, dy: number): "left" | "right" | "up" | "down" | null {
  if (dx === 0 && dy === 0) return null;
  if (Math.abs(dx) >= Math.abs(dy)) return dx > 0 ? "right" : "left";
  return dy > 0 ? "down" : "up";
}

export function directionWord(
  direction: "left" | "right" | "up" | "down",
  lang: Lang = "it",
): string {
  switch (direction) {
    case "left":
      return translate(lang, "format.dirLeft");
    case "right":
      return translate(lang, "format.dirRight");
    case "up":
      return translate(lang, "format.dirUp");
    case "down":
      return translate(lang, "format.dirDown");
  }
}
