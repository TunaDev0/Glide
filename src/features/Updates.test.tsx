import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { I18nProvider } from "../lib/i18n";
import { UpdatePrompt } from "./UpdatePrompt";
import { Updates } from "./Updates";

vi.mock("../lib/ipc", () => ({ backendKind: "tauri" }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => ({})) }));

const base = {
  macos: "1.5.2",
  windows: null,
  progress: null,
  invalid: false,
  available: null,
  ready: null,
  downloading: false,
};

it("offers the update but does not download until the user accepts", async () => {
  render(<I18nProvider pref="it"><UpdatePrompt status={{ ...base, available: "1.5.3" }} /></I18nProvider>);
  expect(invoke).not.toHaveBeenCalled();
  expect(screen.getByText("Glide 1.5.3 è disponibile")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Scarica aggiornamento" }));
  expect(invoke).toHaveBeenCalledWith("glide_update_download", { version: "1.5.3" });
  await screen.findByRole("button", { name: "Scarica aggiornamento" });
});

it("says the package is ready and restarts only on request", () => {
  render(<I18nProvider pref="it"><UpdatePrompt status={{ ...base, ready: "1.5.3" }} /></I18nProvider>);
  expect(screen.getByText("Aggiornamento scaricato")).toBeInTheDocument();
  expect(screen.getByText(/Glide 1.5.3 è pronto/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Riavvia e aggiorna" }));
  expect(invoke).toHaveBeenCalledWith("glide_update_restart", { version: "1.5.3" });
});

it("shows transfer progress without a download or restart action", () => {
  render(<I18nProvider pref="en"><UpdatePrompt status={{ ...base, downloading: true, progress: 42 }} /></I18nProvider>);
  expect(screen.getByRole("status")).toHaveTextContent("42%");
  expect(screen.queryByRole("button", { name: /Download update|Restart and update/ })).toBeNull();
});

it("keeps the same actions in Settings and opens logs", () => {
  render(<I18nProvider pref="en"><Updates status={{ ...base, ready: "1.5.3" }} /></I18nProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Restart and update" }));
  expect(invoke).toHaveBeenCalledWith("glide_update_restart", { version: "1.5.3" });
  fireEvent.click(screen.getByText("Open logs"));
  expect(invoke).toHaveBeenCalledWith("glide_open_logs");
});

it("can be dismissed for the advertised version only", () => {
  const { rerender } = render(<I18nProvider pref="it"><UpdatePrompt status={{ ...base, available: "1.5.3" }} /></I18nProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Più tardi" }));
  expect(screen.queryByText("Glide 1.5.3 è disponibile")).toBeNull();
  rerender(<I18nProvider pref="it"><UpdatePrompt status={{ ...base, available: "1.5.4" }} /></I18nProvider>);
  expect(screen.getByText("Glide 1.5.4 è disponibile")).toBeInTheDocument();
});

it("asks again after verification and preserves the restart in Settings when deferred", () => {
  const view = (status: Partial<typeof base> | { ready: string } | { available: string } | null) =>
    <I18nProvider pref="it"><UpdatePrompt status={status && { ...base, ...status }} /></I18nProvider>;
  const { rerender } = render(view({ available: "1.6.0" }));
  fireEvent.click(screen.getByText("Più tardi"));
  rerender(view(null));
  rerender(view({ available: "1.6.0" }));
  expect(screen.queryByText("Scarica aggiornamento")).toBeNull();
  rerender(view({ downloading: true }));
  expect(screen.getByRole("progressbar")).not.toHaveAttribute("value");
  rerender(view({ ready: "1.6.0" }));
  fireEvent.click(screen.getByText("Più tardi"));
  expect(screen.queryByText("Riavvia e aggiorna")).toBeNull();
  rerender(<I18nProvider pref="it"><Updates status={{ ...base, ready: "1.6.0" }} /></I18nProvider>);
  expect(screen.getByText("Riavvia e aggiorna")).toBeEnabled();
});

it("allows retry after an installation error and doesn't restart again by itself", () => {
  const status = { ...base, ready: "1.6.0" };
  const { rerender } = render(<I18nProvider pref="en"><UpdatePrompt status={status} /></I18nProvider>);
  fireEvent.click(screen.getByText("Restart and update"));
  expect(screen.getByRole("button", { name: "Restart and update" })).toBeDisabled();
  rerender(<I18nProvider pref="en"><UpdatePrompt status={{ ...status, restarting: true, waiting: true }} /></I18nProvider>);
  expect(screen.getByRole("status")).toHaveTextContent("Pause remote control");
  rerender(<I18nProvider pref="en"><UpdatePrompt status={{ ...status, failed: true }} /></I18nProvider>);
  expect(screen.getByRole("alert")).toBeInTheDocument();
  expect(screen.getByText("Restart and update")).toBeEnabled();
});
