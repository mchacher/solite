// The phone's tiles (spec 075, Sowel's MobileWidgetCard and detail sheet cut to the box's types):
// a light toggles on a tap, a shutter opens its sheet.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  dataBinding,
  equipment as equipmentOf,
  orderBinding,
  resetStores,
  zone,
} from "../../test-utils";
import { WidgetGrid } from "./WidgetGrid";
import { MobileZoneCard } from "./MobileZoneCard";
import {
  awning,
  button,
  door,
  equipmentWidget,
  gate,
  light,
  poolCover,
  poolPump,
  sensor,
  shutter,
  thermostat,
  vmc,
  zoneWidget,
} from "./tile-fixtures";
import type { EquipmentWithDetails, DashboardWidget } from "../../types";

beforeEach(() => {
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: true,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
});

afterEach(() => {
  cleanup();
  resetStores();
  vi.unstubAllGlobals();
});

function grid(widgets: DashboardWidget[], equipments: EquipmentWithDetails[], execute = vi.fn()) {
  const room = zone("z", "Room");
  render(
    <WidgetGrid
      widgets={widgets}
      equipmentMap={new Map(equipments.map((e) => [e.id, e]))}
      zoneMap={new Map([["z", room]])}
      zoneLabels={new Map([["z", "Room"]])}
      equipmentZones={new Map()}
      equipments={equipments}
      editMode={false}
      onExecuteOrder={execute}
      onReorder={() => {}}
      onDelete={() => {}}
      onWrite={async () => {}}
    />,
  );
  return execute;
}

describe("the phone's tiles", () => {
  // Issue 236.
  it("a contact and a light that never reported show a dash", () => {
    const contact = sensor("s", "Door contact", "z", {
      dataBindings: [dataBinding("contact", "contact_door", null, { equipmentId: "s" })],
    });
    const lamp = light("l", "Lamp", "z", false);
    lamp.dataBindings = lamp.dataBindings.map((b) => ({ ...b, value: null }));
    grid([equipmentWidget("w", "s"), equipmentWidget("w2", "l")], [contact, lamp]);
    for (const name of [/Door contact/, /Lamp/]) {
      const tile = screen.getByRole("button", { name }).textContent;
      expect(tile).toContain("\u2013");
      expect(tile).not.toMatch(/Closed|Off/);
    }
  });

  it("an on/off light toggles on a tap", () => {
    const execute = grid([equipmentWidget("w", "l")], [light("l", "Lamp", "z", false)]);
    fireEvent.click(screen.getByRole("button", { name: /Lamp/ }));
    expect(execute).toHaveBeenCalledWith("l", "state", "ON");
  });

  it("a tap drives the light's order as its tile does: not a setting, and a yes/no one by its value", () => {
    const lamp = light("l", "Lamp", "z", false);
    lamp.orderBindings = [orderBinding("l", "child_lock", "boolean"), ...lamp.orderBindings];
    const relay = light("r", "Relay", "z", false);
    relay.orderBindings = [orderBinding("r", "state_l1", "boolean")];
    const execute = grid([equipmentWidget("w", "l"), equipmentWidget("w2", "r")], [lamp, relay]);
    fireEvent.click(screen.getByRole("button", { name: /Lamp/ }));
    expect(execute).toHaveBeenLastCalledWith("l", "state", "ON");
    fireEvent.click(screen.getByRole("button", { name: /Relay/ }));
    expect(execute).toHaveBeenLastCalledWith("r", "state_l1", true);
  });

  it("a shutter tap opens the detail sheet with the shutter's controls", async () => {
    const execute = grid([equipmentWidget("w", "sh")], [shutter("sh", "Shutter", "z", 40)]);
    fireEvent.click(screen.getByRole("button", { name: /Shutter/ }));
    // The sheet is a lazy chunk: it shows when loaded, titled with the tile's name.
    expect(await screen.findByRole("heading", { name: "Shutter" })).toBeTruthy();
    const sheet = screen.getByRole("heading", { name: "Shutter" }).closest(".animate-slide-up")!;
    const buttons = Array.from(sheet.querySelectorAll("button"));
    // close, open, stop, close of the shutter
    expect(buttons.length).toBe(4);
    fireEvent.click(buttons[1]);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("sh", "state", "OPEN"));
  });

  it("a button is a sensor, as Sowel's: its drawing and its last action", () => {
    grid([equipmentWidget("w", "b")], [button("b", "Switch button", "z")]);
    // No tap leads anywhere for a button: its card is not a button, but it shows what a sensor's does.
    const tile = screen.getByText("Switch button").closest(".card, div")!.parentElement!;
    expect(tile.querySelector("svg")).not.toBeNull();
    expect(tile.textContent).toContain("single");
  });

  it("joins the state lines with an en dash, as Sowel's joinStateLines", () => {
    grid([equipmentWidget("w", "s")], [sensor("s", "Climate", "z")]);
    const line = screen.getByText(/12\.6.*59/);
    expect(line.textContent).toMatch(/^12\.6.{1,2}\u2013 59/);
    expect(line.textContent).not.toContain(",");
  });

  it("a thermostat that is off reads 'temperature – off'", () => {
    const eq = thermostat("th", "Heating", "z");
    eq.dataBindings.push({
      ...eq.dataBindings[0],
      id: "run",
      alias: "state",
      category: "on_off_state",
      value: false,
      unit: undefined,
    });
    grid([equipmentWidget("w", "th")], [eq]);
    const tile = screen.getByRole("button", { name: /Heating/ });
    expect(tile.textContent).toMatch(/\u2013 off/);
  });

  it("a zone tile opens its sheet, named by its text then the gesture", async () => {
    grid([zoneWidget("w", "z", "lights")], [light("l", "Lamp", "z", true)]);
    const tile = screen.getByRole("button", { name: /^Room.*1.*, open details$/ });
    fireEvent.click(tile);
    expect(await screen.findByText("All lights off")).toBeTruthy();
  });
});

describe("the phone's ventilation card (spec 094)", () => {
  it("shows the speed word and a tap opens the sheet, whose control sends the speed", async () => {
    const execute = grid(
      [equipmentWidget("w", "vm")],
      [vmc("vm", "Ventilation", "z", true, false)],
    );
    const tile = screen.getByRole("button", { name: /Ventilation/ });
    expect(tile.textContent).toContain("V1");
    expect(tile.querySelector("svg.lucide-fan")).not.toBeNull();
    fireEvent.click(tile);
    const heading = await screen.findByRole("heading", { name: "Ventilation" });
    const sheet = heading.closest(".animate-slide-up")!;
    const names = Array.from(sheet.querySelectorAll("button")).map((b) => b.textContent);
    expect(names).toEqual(expect.arrayContaining(["Off", "V1", "V2"]));
    fireEvent.click(
      Array.from(sheet.querySelectorAll("button")).find((b) => b.textContent === "V2")!,
    );
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("vm", "speed", "v2"));
  });
});

describe("the phone's tiles of spec 091", () => {
  it("a gate acts on a tap: the command with no value, and says its state", () => {
    const execute = grid([equipmentWidget("w", "ga")], [gate("ga", "Gate", "z", "closed")]);
    const tile = screen.getByRole("button", { name: /Gate/ });
    expect(tile.textContent).toContain("Closed");
    fireEvent.click(tile);
    expect(execute).toHaveBeenCalledWith("ga", "command", null);
  });

  it("a gate with an enum command, or disabled, does nothing on a tap", () => {
    const execute = grid(
      [equipmentWidget("w", "ga")],
      [gate("ga", "Gate", "z", "closed", { orderType: "enum" })],
    );
    fireEvent.click(screen.getByText("Gate"));
    expect(execute).not.toHaveBeenCalled();
  });

  it("a pool pump toggles on a tap, through its descriptor", () => {
    const execute = grid([equipmentWidget("w", "pp")], [poolPump("pp", "Pump", "z", false)]);
    fireEvent.click(screen.getByRole("button", { name: /Pump/ }));
    expect(execute).toHaveBeenCalledWith("pp", "state", "ON");
  });

  it("an awning, a door and a pool cover open the shutter's sheet and say their words", async () => {
    for (const [equipment, word, title] of [
      [awning("a", "Awning", "z", 100), "Deployed", "Retract"],
      [door("d", "Door", "z", { word: "FAULT" }), "Fault", "Open"],
      [poolCover("c", "Cover", "z", 0), "Closed", "Open"],
    ] as const) {
      grid([equipmentWidget("w", equipment.id)], [equipment]);
      const tile = screen.getByRole("button", { name: new RegExp(equipment.name) });
      expect(tile.textContent).toContain(word);
      fireEvent.click(tile);
      expect(await screen.findByTitle(title)).toBeTruthy();
      cleanup();
    }
  });
});

describe("MobileZoneCard", () => {
  it("keeps the title and the state in its name, then the gesture", () => {
    const room = zone("z", "Salon");
    render(
      <MobileZoneCard
        widget={zoneWidget("w", "z", "lights")}
        zone={room}
        equipments={[light("l", "Lamp", "z", true)]}
        onClick={() => {}}
      />,
    );
    const button = screen.getByRole("button", { name: /^Salon.*1.*, open details$/ });
    expect(button.getAttribute("aria-label")).toBeNull();
  });

  it("the sensors card tells a smoke alert, and nothing when all is well", () => {
    const smoke = (value: boolean) =>
      equipmentOf("s", "Detector", "sensor", "z", {
        dataBindings: [dataBinding("smoke", "smoke", value, { equipmentId: "s" })],
      });
    const card = (value: boolean) => (
      <MobileZoneCard
        widget={zoneWidget("w", "z", "sensors")}
        zone={zone("z", "Salon")}
        equipments={[smoke(value)]}
      />
    );
    const { rerender } = render(card(true));
    expect(screen.getByText("Smoke").className).toContain("text-error");
    rerender(card(false));
    expect(screen.queryByText("Smoke")).toBeNull();
  });
});

describe("the sheet of a thermostat that is on (spec 126)", () => {
  it("offers Turn off and sends the power off", () => {
    const on = thermostat("th", "Heating", "z");
    on.dataBindings.push(dataBinding("state", "on_off_state", true, { equipmentId: "th" }));
    on.orderBindings.push(orderBinding("th", "power", "boolean", { category: "toggle_power" }));
    const execute = grid([equipmentWidget("w", "th")], [on]);
    fireEvent.click(screen.getByRole("button", { name: /Heating/ }));
    fireEvent.click(screen.getByRole("button", { name: "Turn off" }));
    expect(execute).toHaveBeenCalledWith("th", "power", false);
  });
});
