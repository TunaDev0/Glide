import { describe, expect, it, vi } from "vitest";
import { render, screen, fireEvent, within } from "@testing-library/react";
import { ReadyView } from "./ReadyView";
import { PairingView } from "./PairingView";
import { PermissionsView } from "./PermissionsView";
import { SearchingView } from "./SearchingView";
import { SettingsView } from "./SettingsView";
import { Toast } from "../components/Toast";
import { I18nProvider } from "../lib/i18n";
import type { GlideApi } from "../lib/ipc";
import type { PairedDeviceView, Snapshot } from "../lib/types";

const ALL_OK = { accessibility: true, inputMonitoring: true, postEvents: true };
const ME = "aa".repeat(32);
const PEER = "bb".repeat(32);
const WIN = "cc".repeat(32);
const PEER_SUMMARY = { deviceId: PEER, name: "Studio", model: "MacBookPro18,3", platform: "macos" };
const WIN_SUMMARY = { deviceId: WIN, name: "PC Windows", model: "Desktop", platform: "windows" };

function makeActions(): GlideApi {
  const snap = vi.fn(async () => baseSnapshot());
  const noop = vi.fn(async () => undefined);
  return {
    startSearch: snap,
    stopSearch: snap,
    pairWith: snap,
    respondPairing: snap,
    cancelPairing: snap,
    openPermissionSettings: noop,
    refreshPermissions: snap,
    cancelPermissions: snap,
    restartApp: noop,
    setLayout: snap,
    resetLayout: snap,
    browse: snap,
    closeBrowse: snap,
    startRemote: snap,
    pauseRemote: snap,
    resumeRemote: snap,
    endSession: snap,
    retryNow: snap,
    updateSettings: snap,
    forgetDevice: snap,
    allowControl: snap,
    dismissNotice: snap,
    dismissError: snap,
    quit: noop,
  } as unknown as GlideApi;
}

function paired(summary = PEER_SUMMARY): PairedDeviceView {
  const isWindows = summary.deviceId === WIN_SUMMARY.deviceId;
  return {
    ...summary,
    pairedAt: Date.now() - 1000,
    lastSeenAt: Date.now(),
    reachable: true,
    connected: true,
    permissions: { ...ALL_OK },
    reconnect: null,
    screenWidth: isWindows ? 1920 : 1512,
    screenHeight: isWindows ? 1080 : 982,
  };
}

function baseSnapshot(): Snapshot {
  return {
    schemaVersion: 2,
    revision: 1,
    phase: { kind: "searching", devices: [], scanning: true },
    self: {
      deviceId: ME,
      name: "Mac di Tuna",
      model: "Mac14,2",
      platform: "macos",
      screenWidth: 1728,
      screenHeight: 1117,
      permissions: { ...ALL_OK },
    },
    settings: { deviceName: "Mac di Tuna", clipboardSync: true, launchAtLogin: true, gesturesEnabled: true, language: "system" },
    devices: [],
    layout: [
      { deviceId: ME, name: "Mac di Tuna", platform: "macos", x: 0, y: 0, isSelf: true, connected: true, screenWidth: 1728, screenHeight: 1117 },
    ],
    pending: [],
    notice: null,
    version: "0.3.0",
    updatedAt: Date.now(),
  };
}

function withPhase(phase: Snapshot["phase"], extra: Partial<Snapshot> = {}): Snapshot {
  return {
    ...baseSnapshot(),
    phase,
    devices: [paired(), paired(WIN_SUMMARY)],
    layout: [
      { deviceId: ME, name: "Mac di Tuna", platform: "macos", x: 0, y: 0, isSelf: true, connected: true, screenWidth: 1728, screenHeight: 1117 },
      { deviceId: PEER, name: "Studio", platform: "macos", x: 1, y: 0, isSelf: false, connected: true, screenWidth: 1512, screenHeight: 982 },
      { deviceId: WIN, name: "PC Windows", platform: "windows", x: 0, y: -1, isSelf: false, connected: true, screenWidth: 1920, screenHeight: 1080, monitors: [
        { id: 11, x: 0, y: 0, width: 1920, height: 1080, pixelWidth: 1920, pixelHeight: 1080, primary: true },
        { id: 12, x: 1920, y: 0, width: 1920, height: 1080, pixelWidth: 1920, pixelHeight: 1080, primary: false },
      ] },
    ],
    ...extra,
  };
}

describe("SearchingView", () => {
  it("shows discovered devices and starts pairing on click", () => {
    const actions = makeActions();
    const snapshot = baseSnapshot();
    snapshot.phase = {
      kind: "searching",
      scanning: true,
      devices: [
        {
          ...PEER_SUMMARY,
          paired: false,
          lastSeenAt: Date.now(),
          screenWidth: 1440,
          screenHeight: 900,
        },
      ],
    };
    render(<SearchingView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("Trova gli altri computer")).toBeInTheDocument();
    expect(screen.getByText("Studio")).toBeInTheDocument();
    expect(screen.getByText(/1440 × 900/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Associa" }));
    expect(actions.pairWith).toHaveBeenCalledWith(PEER);
  });
});

describe("PairingView", () => {
  it("renders the code and sends a confirm decision", () => {
    const actions = makeActions();
    const now = Date.now();
    const snapshot = withPhase(
      {
        kind: "pairing",
        invite: {
          inviteId: "inv-1",
          code: "418902",
          role: "host",
          peer: PEER_SUMMARY,
          createdAt: now,
          expiresAt: now + 60_000,
          localDecision: "pending",
          peerConfirmed: false,
        },
      },
      { devices: [], layout: baseSnapshot().layout },
    );
    render(<PairingView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("Conferma l'associazione")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Conferma associazione/ }));
    expect(actions.respondPairing).toHaveBeenCalledWith("inv-1", "confirm");
  });
});

describe("PermissionsView", () => {
  it("opens the matching macOS pane for a single permission", () => {
    const actions = makeActions();
    const snapshot = withPhase(
      { kind: "permissions", missing: ["inputMonitoring"], resume: "startRemote" },
      {
        self: {
          ...baseSnapshot().self,
          permissions: { accessibility: true, inputMonitoring: false, postEvents: true },
        },
      },
    );
    render(<PermissionsView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("2 di 3 concesse")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Apri" }));
    expect(actions.openPermissionSettings).toHaveBeenCalledWith("input");
  });
});

describe("ReadyView", () => {
  it("keeps all tiles and pairing available on a large desk", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    for (let i = 1; i <= 22; i++) {
      const peer = paired({ ...PEER_SUMMARY, name: "Desk " + i, deviceId: i.toString(16).padStart(64, "0") });
      snapshot.devices.push(peer);
      snapshot.layout.push({ ...snapshot.layout[1], name: peer.name, deviceId: peer.deviceId, x: i + 1, y: 0.5 });
    }
    const { container } = render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(container.querySelectorAll(".desk-tile")).toHaveLength(25);
    fireEvent.click(screen.getByRole("button", { name: "Aggiungi computer" }));
    expect(actions.browse).toHaveBeenCalledOnce();
  });

  it("asks before a newly paired computer can control this one", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    snapshot.devices[0] = { ...snapshot.devices[0], allowControl: false };
    render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    fireEvent.click(screen.getByRole("button", { name: "Consenti controllo" }));
    expect(actions.allowControl).toHaveBeenCalledWith(snapshot.devices[0].deviceId);
  });

  it("shows the desk with every computer and starts remote control", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("Disposizione schermi")).toBeInTheDocument();
    expect(screen.getByText("Studio")).toBeInTheDocument();
    expect(screen.getByText("PC Windows")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Aggiungi computer" }));
    expect(actions.browse).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Ripristina" }));
    expect(actions.resetLayout).toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: /Inizia controllo remoto/ }));
    expect(actions.startRemote).toHaveBeenCalled();
  });

  it("shows each screen size and a visible drag hint on the canvas", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("1728 × 1117")).toBeInTheDocument();
    expect(screen.getByText("1512 × 982")).toBeInTheDocument();
    expect(screen.getByText("1920 × 1080")).toBeInTheDocument();
    expect(screen.getByText(/Trascina per allineare.*muovere liberamente/)).toBeInTheDocument();
    const tile = screen.getByRole("button", { name: /PC Windows.*schermo 1920 × 1080/ });
    expect(tile).toHaveAttribute("aria-describedby");
    expect(tile).toHaveAttribute("title", "Trascina o usa le frecce per spostare");
  });

  it("renders English UI when the provider is set to English", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" }, {
      settings: { ...baseSnapshot().settings, language: "en" },
    });
    render(
      <I18nProvider pref="en">
        <ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />
      </I18nProvider>,
    );
    expect(screen.getByText("Screen layout")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Start remote control/ })).toBeInTheDocument();
    expect(screen.getByText(/Drag to align.*move freely/)).toBeInTheDocument();
    expect(screen.getByText("1920 × 1080")).toBeInTheDocument();
  });

  it("renders every monitor of every computer, scaled to its real size", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    const { container } = render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    // This Mac + Studio + the two Windows displays.
    expect(container.querySelectorAll("[data-monitor-id]")).toHaveLength(4);
    expect(screen.getByText("2 schermi")).toBeInTheDocument();
    const windowsTile = within(screen.getByRole("group")).getByRole("button", { name: /PC Windows/ });
    const boxes = windowsTile.querySelectorAll("[data-monitor-id]");
    expect(boxes).toHaveLength(2);
    // Same physical size and side-by-side: identical widths, the second to the right.
    const first = boxes[0] as HTMLElement;
    const second = boxes[1] as HTMLElement;
    expect(first.style.width).toBe(second.style.width);
    expect(parseFloat(second.style.left)).toBeGreaterThan(parseFloat(first.style.left));
    expect(second.title).toContain("1920 × 1080");
  });

  it("copes with Glide 1.0.0 snapshots without screen sizes or language", () => {
    const actions = makeActions();
    const legacy = baseSnapshot();
    legacy.layout = [
      { deviceId: ME, name: "Mac di Tuna", platform: "macos", x: 0, y: 0, isSelf: true, connected: true },
    ];
    render(<ReadyView snapshot={legacy} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("Disposizione schermi")).toBeInTheDocument();
    expect(screen.queryByText(/×/)).not.toBeInTheDocument();
  });

  it("warns when a peer is missing permissions", () => {
    const actions = makeActions();
    const snapshot = withPhase(
      { kind: "ready" },
      {
        devices: [
          { ...paired(), permissions: { accessibility: true, inputMonitoring: false, postEvents: true } },
          paired(WIN_SUMMARY),
        ],
      },
    );
    render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    expect(screen.getByText("Autorizzazioni mancanti su Studio")).toBeInTheDocument();
  });

  it("moves a tile with the keyboard", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    render(<ReadyView snapshot={snapshot} actions={actions} onOpenSettings={() => {}} />);
    const tile = within(screen.getByRole("group")).getByRole("button", { name: /PC Windows/ });
    fireEvent.keyDown(tile, { key: "ArrowUp" });
    expect(actions.setLayout).toHaveBeenCalledWith(WIN, 0, -2);
  });
});


describe("SettingsView", () => {
  it("shows peer screen sizes and saves the language preference", () => {
    const actions = makeActions();
    const snapshot = withPhase({ kind: "ready" });
    render(<SettingsView snapshot={snapshot} actions={actions} onClose={() => {}} />);

    expect(screen.getByText(/1512 × 982/)).toBeInTheDocument();
    expect(screen.getByText(/1920 × 1080/)).toBeInTheDocument();

    const select = screen.getByLabelText("Lingua");
    expect(select).toHaveValue("system");
    fireEvent.change(select, { target: { value: "en" } });
    expect(actions.updateSettings).toHaveBeenCalledWith({ language: "en" });
  });

  it("renders settings in English", () => {
    const actions = makeActions();
    const snapshot = withPhase(
      { kind: "ready" },
      { settings: { ...baseSnapshot().settings, language: "en" } },
    );
    render(
      <I18nProvider pref="en">
        <SettingsView snapshot={snapshot} actions={actions} onClose={() => {}} />
      </I18nProvider>,
    );
    expect(screen.getByRole("heading", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByText("Preferences")).toBeInTheDocument();
    expect(screen.getByText("Trackpad gestures")).toBeInTheDocument();
    expect(screen.getByLabelText("Language")).toHaveValue("en");
  });
});

describe("Toast", () => {
  it("localizes keyed notices and keeps legacy messages", () => {
    const { rerender } = render(
      <I18nProvider pref="en">
        <Toast
          notice={{
            id: "n1",
            tone: "info",
            message: "Dispositivo dimenticato.",
            timeoutMs: 7000,
            key: "notice.deviceForgotten",
          }}
          onDismiss={() => {}}
        />
      </I18nProvider>,
    );
    expect(screen.getByText("Device forgotten.")).toBeInTheDocument();

    rerender(
      <I18nProvider pref="en">
        <Toast
          notice={{
            id: "n2",
            tone: "info",
            message: "Messaggio precedente.",
            timeoutMs: 7000,
          }}
          onDismiss={() => {}}
        />
      </I18nProvider>,
    );
    expect(screen.getByText("Messaggio precedente.")).toBeInTheDocument();
  });
});

it("links the roster to the desk, zooms and opens access settings before control", () => {
  const snapshot = withPhase({kind:"ready"});
  snapshot.self.permissions.inputMonitoring=false;
  const open=vi.fn();
  const {container}=render(<ReadyView snapshot={snapshot} actions={makeActions()} onOpenSettings={open}/>);
  fireEvent.click(screen.getByText("Studio"));
  expect(container.querySelector(".desk-tile.is-selected")).toHaveAccessibleName(/Studio/);
  fireEvent.click(screen.getByRole("button",{name:"Ingrandisci"}));
  expect(screen.getByText("150%")).toBeVisible();
  expect(screen.queryByText("Inizia controllo remoto")).toBeNull();
  fireEvent.click(screen.getByText("Apri Impostazioni"));
  expect(open).toHaveBeenCalledWith("permissions");
});
