import { describe, expect, it } from "vitest";
import { interpolate, noticeText, resolveLanguage, translate } from "./i18n";
import type { Notice } from "./types";

describe("i18n", () => {
  it("resolves explicit and system preferences", () => {
    expect(resolveLanguage("it", "en-US")).toBe("it");
    expect(resolveLanguage("en", "it-IT")).toBe("en");
    expect(resolveLanguage("system", "en-GB")).toBe("en");
    expect(resolveLanguage("system", "it-IT")).toBe("it");
    // Unknown system languages fall back to Italian.
    expect(resolveLanguage("system", "fr-FR")).toBe("it");
    // Older snapshots have no language field: behave like "system".
    expect(resolveLanguage(undefined, "en-US")).toBe("en");
  });

  it("translates with positional parameters", () => {
    expect(translate("it", "pairing.waitingPeer", ["Studio"])).toBe(
      "In attesa che Studio confermi…",
    );
    expect(translate("en", "pairing.waitingPeer", ["Studio"])).toBe(
      "Waiting for Studio to confirm…",
    );
    expect(interpolate("{0} di {1}", [2, 3])).toBe("2 di 3");
    expect(interpolate("{0} di {1}", [2])).toBe("2 di {1}");
    expect(interpolate("nessun segnaposto", [1])).toBe("nessun segnaposto");
  });

  it("falls back gracefully for missing keys", () => {
    expect(translate("en", "chiave.inesistente")).toBe("chiave.inesistente");
  });

  it("localizes keyed notices and keeps legacy ones as-is", () => {
    const keyed: Notice = {
      id: "n1",
      tone: "info",
      message: "Dispositivo dimenticato.",
      timeoutMs: 7000,
      key: "notice.deviceForgotten",
      params: [],
    };
    expect(noticeText(keyed, "it")).toBe("Dispositivo dimenticato.");
    expect(noticeText(keyed, "en")).toBe("Device forgotten.");

    const legacy: Notice = {
      id: "n2",
      tone: "warning",
      message: "Messaggio da una versione precedente.",
      timeoutMs: 7000,
    };
    expect(noticeText(legacy, "en")).toBe("Messaggio da una versione precedente.");

    const params: Notice = {
      id: "n3",
      tone: "success",
      message: "Riconnesso a Studio.",
      timeoutMs: 7000,
      key: "notice.reconnected",
      params: ["Studio"],
    };
    expect(noticeText(params, "en")).toBe("Reconnected to Studio.");
  });
});
