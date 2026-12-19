import { expect, it } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import App from "../App";
import { demoApi } from "../lib/demo";

it("keeps the desk, shortcuts and zoom through control, pause, resume and stop", async () => {
  await demoApi.endSession();
  sessionStorage.clear();
  const {container}=render(<App/>);
  fireEvent.click(await screen.findByRole("button",{name:/Zoom in|Ingrandisci/}));
  const labels = () => [...container.querySelectorAll(".roster-item strong")].map(el=>el.textContent);
  const order=labels();
  expect(order.length).toBe(3);
  for (const action of [/Start remote control|Inizia controllo remoto/,/^Pause$|^Pausa$/, /Resume session|Riprendi sessione/, /End session|Termina sessione/]) {
    const button=await screen.findByRole("button",{name:action});
    expect(labels()).toEqual(order);
    expect(container.querySelectorAll(".workspace .screen-number")).toHaveLength(3);
    expect(container.querySelector(".map-panel footer .shortcut")).toBeVisible();
    expect(screen.getByText("150%")).toBeVisible();
    fireEvent.click(button);
  }
  expect(await screen.findByRole("button",{name:/Start remote control|Inizia controllo remoto/})).toBeVisible();
  expect(screen.getByText("150%")).toBeVisible();
  sessionStorage.clear();
});
