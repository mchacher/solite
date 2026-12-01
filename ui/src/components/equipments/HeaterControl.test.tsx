// Sowel's HeaterControl, relay wiring (spec 084): the orders it sends and the unknown state.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { heater } from "../dashboard/tile-fixtures";
import { HeaterControl, HeaterModeBadge } from "./HeaterControl";

afterEach(cleanup);

describe("HeaterControl, full view", () => {
  it("shows comfort for a relay that is off, and the button to eco sends ON", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl equipment={heater("h", "Radiator", "z", false)} onExecuteOrder={execute} />,
    );
    expect(screen.getByText("Comfort", { selector: "div" })).toBeTruthy();
    expect(screen.getByText("Relay off")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Switch to eco" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", "ON"));
  });

  it("shows eco for a relay that is on, and the button to comfort sends OFF", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl equipment={heater("h", "Radiator", "z", "ON")} onExecuteOrder={execute} />,
    );
    expect(screen.getByText("Eco", { selector: "div" })).toBeTruthy();
    expect(screen.getByText("Relay on")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Switch to comfort" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", "OFF"));
  });

  it("sends the spelling of the order's enum", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl
        equipment={heater("h", "Radiator", "z", false, ["on", "off"])}
        onExecuteOrder={execute}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Switch to eco" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", "on"));
  });

  it("with no reading shows Unknown and both buttons, and assumes nothing", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl equipment={heater("h", "Radiator", "z", null)} onExecuteOrder={execute} />,
    );
    expect(screen.getByText("Unknown")).toBeTruthy();
    expect(screen.queryByText("Relay on")).toBeNull();
    expect(screen.queryByText("Relay off")).toBeNull();
    expect(execute).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /Eco/ }));
    await vi.waitFor(() => expect(execute).toHaveBeenLastCalledWith("state", "ON"));
    await vi.waitFor(() =>
      expect((screen.getByRole("button", { name: /Comfort/ }) as HTMLButtonElement).disabled).toBe(
        false,
      ),
    );
    fireEvent.click(screen.getByRole("button", { name: /Comfort/ }));
    await vi.waitFor(() => expect(execute).toHaveBeenLastCalledWith("state", "OFF"));
  });
});

describe("HeaterControl, compact", () => {
  it("shows the mode pill and a toggle titled by what a tap does", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl
        equipment={heater("h", "Radiator", "z", false)}
        onExecuteOrder={execute}
        compact
      />,
    );
    expect(screen.getByText("Comfort")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Switch to eco"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", "ON"));
  });

  it("puts the heater in comfort from an unknown state on a tap", async () => {
    const execute = vi.fn(async () => {});
    render(
      <HeaterControl
        equipment={heater("h", "Radiator", "z", null)}
        onExecuteOrder={execute}
        compact
        withReadings={false}
      />,
    );
    expect(screen.queryByText("Unknown")).toBeNull();
    fireEvent.click(screen.getByTitle("Switch to comfort"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("state", "OFF"));
  });

  it("draws no toggle for a heater with no on/off order", () => {
    const eq = { ...heater("h", "Radiator", "z", true), orderBindings: [] };
    render(<HeaterControl equipment={eq} onExecuteOrder={vi.fn()} compact />);
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("HeaterModeBadge", () => {
  it("reads Unknown with no reading", () => {
    render(<HeaterModeBadge equipment={heater("h", "Radiator", "z", null)} />);
    expect(screen.getByText("Unknown")).toBeTruthy();
  });
});
