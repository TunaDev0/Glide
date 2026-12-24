/**
 * Browser-only preview backend. Used only when the UI runs outside Tauri
 * (e.g. `npm run dev` opened in a normal browser) so screens can be inspected.
 * The real app always talks to the Rust runtime through ipc.ts.
 */

import type { DiscoveredDevice, LayoutDeviceView, PairedDeviceView, Phase, Snapshot, SettingsPatch } from "./types";

const ME = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
const STUDIO = "7f0e9d8c7b6a594837261504f3e2d1c0b9a897867564534231201f0e0d0c0b0a";
const WINDOWS = "5c1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f809";

const DEVICES: DiscoveredDevice[] = [
  {
    deviceId: "3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b",
    name: "MacBook Air di Giulia",
    model: "MacBookAir10,1",
    platform: "macos",
    paired: false,
    lastSeenAt: Date.now(),
    screenWidth: 1440,
    screenHeight: 900,
  },
  {
    deviceId: "9a8b7c6d5e4f30211203f4e5d6c7b8a99a8b7c6d5e4f30211203f4e5d6c7b8a9",
    name: "PC ufficio",
    model: "Desktop",
    platform: "windows",
    paired: false,
    lastSeenAt: Date.now(),
    screenWidth: 1920,
    screenHeight: 1080,
  },
];

const STUDIO_SUMMARY = {
  deviceId: STUDIO,
  name: "Studio",
  model: "MacBookPro18,3",
  platform: "macos",
  screenWidth: 1512,
  screenHeight: 982,
  monitors: [
    { id: 1, x: 0, y: 0, width: 1512, height: 982, pixelWidth: 3024, pixelHeight: 1964, primary: true },
  ],
};
const WINDOWS_SUMMARY = {
  deviceId: WINDOWS,
  name: "PC Windows",
  model: "Desktop",
  platform: "windows",
  screenWidth: 1920,
  screenHeight: 1080,
  monitors: [
    { id: 11, x: 0, y: 0, width: 1920, height: 1080, pixelWidth: 1920, pixelHeight: 1080, primary: true },
    { id: 12, x: 1920, y: -180, width: 2560, height: 1440, pixelWidth: 2560, pixelHeight: 1440, primary: false },
  ],
};
const SELF_MONITORS = [
  { id: 1, x: 0, y: 0, width: 1728, height: 1117, pixelWidth: 3456, pixelHeight: 2234, primary: true },
];
const ALL_OK = { accessibility: true, inputMonitoring: true, postEvents: true };

function paired(summary: typeof STUDIO_SUMMARY, connected = true): PairedDeviceView {
  return {
    ...summary,
    pairedAt: Date.now() - 86_400_000,
    lastSeenAt: Date.now(),
    reachable: true,
    connected,
    permissions: { ...ALL_OK },
    reconnect: null,
  };
}

function baseSession(insidePeer: boolean, role: "controller" | "controlled" = "controller") {
  const now = Date.now();
  return {
    sessionId: "a1b2c3d4-7f0e9d8c-1",
    role,
    peer: insidePeer || role === "controlled" ? STUDIO_SUMMARY : { ...STUDIO_SUMMARY },
    insidePeer,
    connectedAt: now - 42_000,
    streamStartedAt: now - 12_000,
    pausedAt: null,
    quality: "good",
    inputActive: insidePeer || role === "controlled",
    reconnect: null,
  };
}

function triangle(): LayoutDeviceView[] {
  return [
    { deviceId: ME, name: "Mac di Tuna", platform: "macos", x: 0, y: 0, isSelf: true, connected: true, screenWidth: 1728, screenHeight: 1117, monitors: SELF_MONITORS },
    { deviceId: STUDIO, name: "Studio", platform: "macos", x: 1, y: 0, isSelf: false, connected: true, screenWidth: 1512, screenHeight: 982, monitors: STUDIO_SUMMARY.monitors },
    { deviceId: WINDOWS, name: "PC Windows", platform: "windows", x: 0, y: -1, isSelf: false, connected: true, screenWidth: 1920, screenHeight: 1080, monitors: WINDOWS_SUMMARY.monitors },
  ];
}

function baseSnapshot(): Snapshot {
  return {
    schemaVersion: 2,
    revision: 1,
    phase: { kind: "searching", devices: DEVICES, scanning: true },
    self: {
      deviceId: ME,
      name: "Mac di Tuna",
      model: "Mac14,2",
      platform: "macos",
      screenWidth: 1728,
      screenHeight: 1117,
      monitors: SELF_MONITORS,
      permissions: { ...ALL_OK },
    },
    settings: { deviceName: "Mac di Tuna", clipboardSync: true, launchAtLogin: true, gesturesEnabled: true, language: "system" },
    devices: [],
    layout: [
      { deviceId: ME, name: "Mac di Tuna", platform: "macos", x: 0, y: 0, isSelf: true, connected: true, screenWidth: 1728, screenHeight: 1117, monitors: SELF_MONITORS },
    ],
    pending: [],
    notice: null,
    version: "1.5.5",
    updatedAt: Date.now(),
  };
}

function readySnapshot(): Snapshot {
  return {
    ...baseSnapshot(),
    phase: { kind: "ready" },
    devices: [paired(STUDIO_SUMMARY), paired(WINDOWS_SUMMARY)],
    layout: triangle(),
  };
}

function pickPhase(kind: string): Snapshot {
  switch (kind) {
    case "discovery": {
      const desk = readySnapshot();
      return {
        ...desk,
        devices: desk.devices.map(peer => ({ ...peer, connected:false, reachable:true })),
        phase: {kind:"searching", devices:[], scanning:true},
        self: { ...desk.self, permissions:{ accessibility:false, inputMonitoring:false, postEvents:false } },
      };
    }
    case "searching":
      return baseSnapshot();
    case "pairing": {
      const now = Date.now();
      return {
        ...baseSnapshot(),
        phase: {
          kind: "pairing",
          invite: {
            inviteId: "inv-demo",
            code: "418902",
            role: "host",
            peer: {
              deviceId: DEVICES[0].deviceId,
              name: DEVICES[0].name,
              model: DEVICES[0].model,
              platform: DEVICES[0].platform,
            },
            createdAt: now,
            expiresAt: now + 90_000,
            localDecision: "pending",
            peerConfirmed: false,
          },
        },
      };
    }
    case "permissions":
      return {
        ...readySnapshot(),
        self: {
          ...baseSnapshot().self,
          permissions: { accessibility: true, inputMonitoring: false, postEvents: false },
        },
        phase: { kind: "permissions", missing: ["inputMonitoring", "postEvents"], resume: "startRemote" },
      };
    case "ready":
      return readySnapshot();
    case "remote":
      return { ...readySnapshot(), phase: { kind: "remote", session: baseSession(true) } };
    case "controlled":
      return {
        ...readySnapshot(),
        phase: { kind: "remote", session: baseSession(true, "controlled") },
      };
    case "paused":
      return {
        ...readySnapshot(),
        phase: {
          kind: "paused",
          session: { ...baseSession(false), pausedAt: Date.now() - 5_000, inputActive: false },
        },
      };
    case "reconnecting":
      return {
        ...readySnapshot(),
        devices: [
          { ...paired(STUDIO_SUMMARY, false), reachable: false, reconnect: { attempt: 2, maxAttempts: 40, retryAt: Date.now() + 1_600 } },
          { ...paired(WINDOWS_SUMMARY, false), reachable: false, reconnect: { attempt: 1, maxAttempts: 40, retryAt: Date.now() + 2_400 } },
        ],
        phase: {
          kind: "reconnecting",
          peers: [
            { ...paired(STUDIO_SUMMARY, false), reachable: false, reconnect: { attempt: 2, maxAttempts: 40, retryAt: Date.now() + 1_600 } },
            { ...paired(WINDOWS_SUMMARY, false), reachable: false, reconnect: { attempt: 1, maxAttempts: 40, retryAt: Date.now() + 2_400 } },
          ],
        },
      };
    case "error":
      return {
        ...readySnapshot(),
        phase: {
          kind: "error",
          error: { code: "CONNECTION_FAILED", message: "Non è stato possibile ristabilire il collegamento con l'altro computer." },
          canRetry: true,
        },
      };
    default:
      return baseSnapshot();
  }
}

const params = new URLSearchParams(typeof window !== "undefined" ? window.location.search : "");
let current: Snapshot = pickPhase(params.get("demo") ?? "searching");
const subscribers = new Set<(snapshot: Snapshot) => void>();

function emit(next: Snapshot): Snapshot {
  current = { ...next, revision: current.revision + 1, updatedAt: Date.now() };
  subscribers.forEach((handler) => handler(current));
  return current;
}

function mutatePhase(phase: Phase, extra: Partial<Snapshot> = {}): Snapshot {
  return emit({ ...current, phase, ...extra });
}

function notice(
  tone: "success" | "info" | "warning" | "error",
  message: string,
  key?: string,
  params: string[] = [],
): void {
  const id = `demo-${Date.now()}`;
  emit({ ...current, notice: { id, tone, message, timeoutMs: 7000, key, params } });
  window.setTimeout(() => {
    if (current.notice?.id === id) {
      emit({ ...current, notice: null });
    }
  }, 7000);
}

export const demoApi = {
  async getSnapshot(): Promise<Snapshot> {
    return current;
  },
  async onSnapshot(handler: (snapshot: Snapshot) => void): Promise<() => void> {
    subscribers.add(handler);
    return () => subscribers.delete(handler);
  },
  async startSearch(): Promise<Snapshot> {
    return mutatePhase({ kind: "searching", devices: DEVICES, scanning: true });
  },
  async browse(): Promise<Snapshot> {
    return mutatePhase({ kind: "searching", devices: DEVICES, scanning: true });
  },
  async closeBrowse(): Promise<Snapshot> {
    return emit(readySnapshot());
  },
  async stopSearch(): Promise<Snapshot> {
    const devices = current.phase.kind === "searching" ? current.phase.devices : DEVICES;
    return mutatePhase({ kind: "searching", devices, scanning: false });
  },
  async pairWith(deviceId: string): Promise<Snapshot> {
    const device = DEVICES.find((d) => d.deviceId === deviceId) ?? DEVICES[0];
    const now = Date.now();
    return mutatePhase({
      kind: "pairing",
      invite: {
        inviteId: "inv-demo",
        code: "418902",
        role: "host",
        peer: { deviceId: device.deviceId, name: device.name, model: device.model, platform: device.platform },
        createdAt: now,
        expiresAt: now + 90_000,
        localDecision: "pending",
        peerConfirmed: false,
      },
    });
  },
  async respondPairing(_inviteId: string, decision: "confirm" | "reject"): Promise<Snapshot> {
    if (decision === "reject") {
      const next = mutatePhase({ kind: "searching", devices: DEVICES, scanning: true });
      notice("info", "Hai rifiutato l'associazione.", "notice.pairingRejectedByYou");
      return next;
    }
    const next = emit(readySnapshot());
    notice("success", "Associazione completata con Studio.", "notice.pairingComplete", ["Studio"]);
    return next;
  },
  async cancelPairing(): Promise<Snapshot> {
    return mutatePhase({ kind: "searching", devices: DEVICES, scanning: true });
  },
  async openPermissionSettings(_kind: string): Promise<void> {
    notice(
      "info",
      "Anteprima: qui si aprirebbero le Impostazioni di Sistema.",
      "demo.openPermissionSettings",
    );
  },
  async dragApp(): Promise<void> {},
  async refreshPermissions(): Promise<Snapshot> {
    return current;
  },
  async cancelPermissions(): Promise<Snapshot> {
    return emit(readySnapshot());
  },
  async restartApp(): Promise<void> {
    notice("info", "Anteprima: l'app verrebbe riavviata.", "demo.restartApp");
  },
  async setLayout(deviceId: string, x: number, y: number): Promise<Snapshot> {
    return emit({
      ...current,
      layout: current.layout.map((device) =>
        device.deviceId === deviceId ? { ...device, x, y } : device,
      ),
    });
  },
  async resetLayout(): Promise<Snapshot> {
    return emit({ ...current, layout: triangle() });
  },
  async startRemote(): Promise<Snapshot> {
    if (current.phase.kind !== "ready") return current;
    return mutatePhase({ kind: "remote", session: baseSession(false) });
  },
  async pauseRemote(): Promise<Snapshot> {
    if (current.phase.kind !== "remote") return current;
    return mutatePhase({
      kind: "paused",
      session: { ...current.phase.session, pausedAt: Date.now(), inputActive: false },
    });
  },
  async resumeRemote(): Promise<Snapshot> {
    if (current.phase.kind !== "paused") return current;
    return mutatePhase({
      kind: "remote",
      session: { ...current.phase.session, pausedAt: null, inputActive: false },
    });
  },
  async endSession(): Promise<Snapshot> {
    return emit(readySnapshot());
  },
  async retryNow(): Promise<Snapshot> {
    return current;
  },
  async updateSettings(patch: SettingsPatch): Promise<Snapshot> {
    const next = emit({
      ...current,
      settings: { ...current.settings, ...patch },
      self: { ...current.self, name: patch.deviceName ?? current.self.name },
    });
    if (patch.deviceName !== undefined) {
      notice("success", "Nome del dispositivo aggiornato.", "demo.nameUpdated");
    }
    return next;
  },
  async allowControl(deviceId: string): Promise<Snapshot> {
    return emit({
      ...current,
      devices: current.devices.map((device) =>
        device.deviceId === deviceId ? { ...device, allowControl: true } : device,
      ),
    });
  },
  async forgetDevice(deviceId: string): Promise<Snapshot> {
    const next = emit({
      ...current,
      devices: current.devices.filter((device) => device.deviceId !== deviceId),
      layout: current.layout.filter((device) => device.deviceId !== deviceId),
      phase: { kind: "searching", devices: DEVICES, scanning: true },
    });
    notice("info", "Dispositivo dimenticato.", "notice.deviceForgotten");
    return next;
  },
  async dismissNotice(id: string): Promise<Snapshot> {
    if (current.notice?.id !== id) return current;
    return emit({ ...current, notice: null });
  },
  async dismissError(): Promise<Snapshot> {
    return mutatePhase({ kind: "searching", devices: DEVICES, scanning: true });
  },
  async quit(): Promise<void> {
    notice("info", "Anteprima: l'app verrebbe chiusa.", "demo.quit");
  },
};

export type DemoApi = typeof demoApi;
