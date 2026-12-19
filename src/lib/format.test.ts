import { describe, expect, it } from "vitest";
import {
  formatCountdown,
  formatDuration,
  formatResolution,
  initials,
  localExitSide,
  modelLabel,
  otherDeviceLabel,
  roleLabel,
  screenSize,
  shortDeviceId,
  sideWord,
  splitCode,
  thisDeviceLabel,
} from "./format";

describe("format helpers", () => {
  it("formats durations and countdowns", () => {
    expect(formatDuration(0)).toBe("0s");
    expect(formatDuration(75)).toBe("1m 15s");
    expect(formatDuration(-3)).toBe("0s");
    expect(formatCountdown(61_000)).toBe("1:01");
    expect(formatCountdown(0)).toBe("0:00");
  });

  it("formats resolutions", () => {
    expect(formatResolution(1728, 1117)).toBe("1728 × 1117");
    expect(screenSize(1728, 1117)).toBe("1728 × 1117");
    expect(screenSize(0, 0)).toBeNull();
    expect(screenSize(undefined, undefined)).toBeNull();
  });

  it("localizes device and role labels", () => {
    expect(thisDeviceLabel("macos", "it")).toBe("Questo Mac");
    expect(thisDeviceLabel("windows", "it")).toBe("Questo PC");
    expect(otherDeviceLabel("windows", "en")).toBe("Other PC");
    expect(roleLabel("controlled", "it")).toBe("Controllato");
    expect(roleLabel("controlled", "en")).toBe("Controlled");
    expect(roleLabel("controller", "en")).toBe("Controlling");
  });

  it("shortens long device ids and keeps short ones", () => {
    expect(shortDeviceId("abcdef1234567890")).toBe("abcdef…7890");
    expect(shortDeviceId("short")).toBe("short");
  });

  it("derives initials", () => {
    expect(initials("MacBook Air di Giulia")).toBe("MG");
    expect(initials("Studio")).toBe("ST");
    expect(initials("   ")).toBe("M");
  });

  it("maps model identifiers to readable names", () => {
    expect(modelLabel("MacBookPro18,3")).toBe("MacBook Pro");
    expect(modelLabel("MacBookAir10,1")).toBe("MacBook Air");
    expect(modelLabel("iMac21,1")).toBe("iMac");
    expect(modelLabel("Mac14,2")).toBe("Mac");
  });

  it("splits the pairing code into two groups of three", () => {
    expect(splitCode("418902")).toEqual(["418", "902"]);
    expect(splitCode("004290")).toEqual(["004", "290"]);
  });

  it("finds which local edge leads to the peer", () => {
    expect(localExitSide(["local", "remote"])).toBe("right");
    expect(localExitSide(["remote", "local"])).toBe("left");
    expect(sideWord("left")).toBe("sinistro");
    expect(sideWord("right")).toBe("destro");
    expect(sideWord("left", "en")).toBe("left");
  });
});
