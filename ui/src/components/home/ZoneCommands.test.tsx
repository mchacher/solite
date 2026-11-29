import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { aggregate, equipment, mockApi, resetStores, zone } from "../../test-utils";
import type { EquipmentWithDetails } from "../../types";
import { en, fr } from "../../i18n/messages";
import { ZoneCommands } from "./ZoneCommands";
import { ZonePage } from "./ZonePage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

const noOrder = vi.fn(async () => {});

/** A shutter whose move order lists these values (Sowel's way to say it cannot stop). */
function shutter(id: string, zoneId: string, values: string[]): EquipmentWithDetails {
  return equipment(id, id, "shutter", zoneId, {
    orderBindings: [
      {
        id: `ob-${id}`,
        equipmentId: id,
        deviceOrderId: "do",
        alias: "state",
        deviceId: "d",
        deviceName: "Cover",
        key: "state",
        type: "enum",
        category: "shutter_move",
        enumValues: values,
      },
    ],
  });
}

const toolbar = () => screen.queryByRole("toolbar", { name: "Global commands" });

describe("ZoneCommands", () => {
  it("shows the two lights buttons with their titles and no shutter button for a room of lights", () => {
    render(<ZoneCommands hasLights hasShutters={false} loading={null} onCommand={vi.fn()} />);
    const bar = within(toolbar()!);
    expect(bar.getByRole("button", { name: "All lights on" })).toBeTruthy();
    expect(bar.getByRole("button", { name: "All lights off" })).toBeTruthy();
    expect(bar.queryByRole("button", { name: "Open all shutters" })).toBeNull();
    expect(bar.queryByRole("button", { name: "Stop" })).toBeNull();
  });

  it("shows no toolbar for a room with neither lights nor shutters", () => {
    render(
      <ZoneCommands hasLights={false} hasShutters={false} loading={null} onCommand={vi.fn()} />,
    );
    expect(toolbar()).toBeNull();
  });

  it("spins the pressed button and disables every button while a command runs", () => {
    const { container } = render(
      <ZoneCommands hasLights hasShutters loading="allShuttersClose" onCommand={vi.fn()} />,
    );
    const buttons = within(toolbar()!).getAllByRole("button") as HTMLButtonElement[];
    expect(buttons).toHaveLength(5);
    expect(buttons.every((b) => b.disabled)).toBe(true);
    expect(container.querySelectorAll(".animate-spin")).toHaveLength(1);
    expect(buttons[4]!.querySelector(".animate-spin")).not.toBeNull();
  });

  it("has its texts in both languages with no middle dot and no em dash", () => {
    for (const messages of [en, fr]) {
      const keys = Object.keys(messages).filter((k) => k.startsWith("zones.commands."));
      expect(keys.length).toBeGreaterThanOrEqual(6);
      expect(keys.filter((k) => /[·—]/.test(messages[k]!))).toEqual([]);
    }
  });
});

describe("ZoneCommands on the zone page", () => {
  const salon = zone("salon", "Salon", [zone("chambre", "Chambre", [], "salon")], "root");

  it("shows Stop when every shutter of the room and its sub-rooms can stop, and hides it when one cannot", () => {
    const page = (all: EquipmentWithDetails[]) => (
      <ZonePage
        zone={salon}
        aggregate={aggregate({ shuttersTotal: 2, shuttersOpen: 1 })}
        equipments={all.filter((e) => e.zoneId === "salon")}
        allEquipments={all}
        onExecuteOrder={noOrder}
      />
    );
    const { unmount } = render(
      page([
        shutter("s1", "salon", ["OPEN", "CLOSE", "STOP"]),
        shutter("s2", "chambre", ["OPEN", "STOP"]),
      ]),
    );
    expect(within(toolbar()!).getByRole("button", { name: "Stop" })).toBeTruthy();
    unmount();
    // The one that cannot stop is in the sub-room: the room's Stop goes.
    render(
      page([
        shutter("s1", "salon", ["OPEN", "CLOSE", "STOP"]),
        shutter("s2", "chambre", ["OPEN", "CLOSE"]),
      ]),
    );
    expect(within(toolbar()!).queryByRole("button", { name: "Stop" })).toBeNull();
    expect(within(toolbar()!).getByRole("button", { name: "Open all shutters" })).toBeTruthy();
  });

  it("shows no toolbar for a room of neither lights nor shutters", () => {
    render(
      <ZonePage
        zone={salon}
        aggregate={aggregate({ lightsTotal: 0, shuttersTotal: 0 })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    expect(toolbar()).toBeNull();
  });

  it("posts the key of the click to the zone and is busy while it runs", async () => {
    let release: () => void = () => {};
    const api = mockApi({
      "POST /api/v1/zones/salon/orders/allLightsOff": () =>
        new Promise((resolve) => {
          release = () => resolve({ body: { executed: 2, errors: 0 } });
        }),
    });
    render(
      <ZonePage
        zone={salon}
        aggregate={aggregate({ lightsTotal: 2, lightsOn: 2 })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    fireEvent.click(within(toolbar()!).getByRole("button", { name: "All lights off" }));
    await waitFor(() => expect(api.count("POST /api/v1/zones/salon/orders/allLightsOff")).toBe(1));
    expect(api.calls[0]!.body).toBeUndefined();
    const buttons = within(toolbar()!).getAllByRole("button") as HTMLButtonElement[];
    expect(buttons.every((b) => b.disabled)).toBe(true);
    release();
    await waitFor(() => expect(buttons.every((b) => !b.disabled)).toBe(true));
  });

  it("shows nothing for errors or a refusal and enables the buttons again", async () => {
    const api = mockApi({
      "POST /api/v1/zones/salon/orders/allLightsOn": [
        { body: { executed: 0, errors: 2 } },
        { status: 503, body: { error: "Busy" } },
      ],
    });
    render(
      <ZonePage
        zone={salon}
        aggregate={aggregate({ lightsTotal: 2, lightsOn: 0 })}
        equipments={[]}
        onExecuteOrder={noOrder}
      />,
    );
    const on = () =>
      within(toolbar()!).getByRole("button", { name: "All lights on" }) as HTMLButtonElement;
    for (const n of [1, 2]) {
      fireEvent.click(on());
      await waitFor(() => expect(api.count("POST /api/v1/zones/salon/orders/allLightsOn")).toBe(n));
      await waitFor(() => expect(on().disabled).toBe(false));
    }
    expect(screen.queryByRole("alert")).toBeNull();
    expect(document.body.textContent).not.toMatch(/Busy|error/i);
  });
});
