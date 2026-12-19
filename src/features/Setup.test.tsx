import { expect, it, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import App from "../App";
import { demoApi } from "../lib/demo";
import { I18nProvider } from "../lib/i18n";
import { Setup } from "./Setup";

it("guides a first run through discovery and remembers dismissal",async()=>{
  localStorage.clear();
  const app=render(<App/>);
  const input=await screen.findByRole("textbox");
  fireEvent.change(input,{target:{value:"  "}});
  expect(screen.getByRole("button",{name:/Next|Avanti/})).toBeDisabled();
  fireEvent.change(input,{target:{value:"Studio"}});
  fireEvent.click(screen.getByRole("button",{name:/Next|Avanti/}));
  fireEvent.click(screen.getAllByRole("switch")[0]);
  fireEvent.click(screen.getByRole("button",{name:/Save and continue|Salva e continua/}));
  fireEvent.click(await screen.findByRole("button",{name:/^Continue$|^Continua$/}));
  expect(await screen.findByText("4/5")).toBeVisible();
  expect((await demoApi.getSnapshot()).settings).toMatchObject({deviceName:"Studio",clipboardSync:false});
  app.unmount();
  render(<App/>);
  fireEvent.click(await screen.findByRole("button",{name:/Open settings|Apri impostazioni/}));
  fireEvent.click(await screen.findByRole("button",{name:/Setup assistant|Configurazione guidata/}));
  expect(await screen.findByRole("textbox")).toHaveValue("Studio");
});

it("reports a failed save and preserves choices on back",async()=>{
  const snapshot=await demoApi.getSnapshot();
  const actions={...demoApi,updateSettings:vi.fn().mockRejectedValue(new Error())};
  render(<I18nProvider pref="it"><Setup actions={actions} snapshot={snapshot} finish={vi.fn()}/></I18nProvider>);
  fireEvent.click(screen.getByText("Avanti"));
  fireEvent.click(screen.getAllByRole("switch")[0]);
  fireEvent.click(screen.getByText("Salva e continua"));
  expect(await screen.findByRole("alert")).toBeVisible();
  expect(actions.updateSettings).toHaveBeenCalledWith({clipboardSync:!snapshot.settings.clipboardSync});
  fireEvent.click(screen.getByText("Torna indietro"));
  expect(screen.getByRole("textbox")).toHaveValue(snapshot.settings.deviceName);
});
