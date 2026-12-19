import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { I18nProvider } from "../lib/i18n";
import { Updates } from "./Updates";

vi.mock("../lib/ipc", () => ({ backendKind: "tauri" }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const base = { macos: "1.3.0", windows: null, progress: null, invalid: false, available: null };

it("reports a pending automatic update without a folder or install prompt", () => {
  render(<I18nProvider pref="it"><Updates status={{ ...base, available: "1.3.0" }} /></I18nProvider>);
  expect(invoke).not.toHaveBeenCalled();
  expect(screen.getByRole("status")).toHaveTextContent("1.3.0 si installerà automaticamente");
  expect(screen.getAllByRole("button")).toHaveLength(1);
});

it("shows progress and opens logs without offering another platform's package", () => {
  render(<I18nProvider pref="en"><Updates status={{ ...base, progress: 42 }} /></I18nProvider>);
  expect(screen.getByRole("status")).toHaveTextContent("42%");
  expect(screen.queryByText(/Open update/)).toBeNull();
  fireEvent.click(screen.getByText("Open logs"));
  expect(invoke).toHaveBeenCalledWith("glide_open_logs");
});
