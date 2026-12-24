import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { SettingsPatch, Snapshot } from "./types";

export const SNAPSHOT_EVENT = "glide://snapshot";

export const backendKind: "tauri" | "demo" = isTauri() ? "tauri" : "demo";

function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export function getSnapshot(): Promise<Snapshot> {
  return call<Snapshot>("glide_get_snapshot");
}

export async function onSnapshot(
  handler: (snapshot: Snapshot) => void,
): Promise<UnlistenFn> {
  return listen<Snapshot>(SNAPSHOT_EVENT, (event) => handler(event.payload));
}

export const glide = {
  startSearch: () => call<Snapshot>("glide_start_search"),
  stopSearch: () => call<Snapshot>("glide_stop_search"),
  pairWith: (deviceId: string) =>
    call<Snapshot>("glide_pair_with", { deviceId }),
  respondPairing: (inviteId: string, decision: "confirm" | "reject") =>
    call<Snapshot>("glide_respond_pairing", { inviteId, decision }),
  cancelPairing: () => call<Snapshot>("glide_cancel_pairing"),
  openPermissionSettings: (kind: string) =>
    call<void>("glide_open_permission_settings", { kind }),
  dragApp: () => call<void>("glide_drag_app"),
  refreshPermissions: () => call<Snapshot>("glide_refresh_permissions"),
  cancelPermissions: () => call<Snapshot>("glide_cancel_permissions"),
  restartApp: () => call<void>("glide_restart"),
  setLayout: (deviceId: string, x: number, y: number) =>
    call<Snapshot>("glide_set_layout", { deviceId, x, y }),
  resetLayout: () => call<Snapshot>("glide_reset_layout"),
  browse: () => call<Snapshot>("glide_browse"),
  closeBrowse: () => call<Snapshot>("glide_close_browse"),
  startRemote: () => call<Snapshot>("glide_start_remote"),
  pauseRemote: () => call<Snapshot>("glide_pause_remote"),
  resumeRemote: () => call<Snapshot>("glide_resume_remote"),
  endSession: () => call<Snapshot>("glide_end_session"),
  retryNow: () => call<Snapshot>("glide_retry_now"),
  updateSettings: (patch: SettingsPatch) =>
    call<Snapshot>("glide_update_settings", { patch }),
  forgetDevice: (deviceId: string) =>
    call<Snapshot>("glide_forget_device", { deviceId }),
  allowControl: (deviceId: string) =>
    call<Snapshot>("glide_allow_control", { deviceId }),
  dismissNotice: (id: string) => call<Snapshot>("glide_dismiss_notice", { id }),
  dismissError: () => call<Snapshot>("glide_dismiss_error"),
  quit: () => call<void>("glide_quit"),
};

export type GlideApi = typeof glide;
