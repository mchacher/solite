// The equipment tiles (spec 075, Sowel's EquipmentWidget cut to the box's types): what each shows
// and the order it sends.
import { cleanup, fireEvent, render, screen, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { dataBinding, equipment as equipmentOf, orderBinding, resetStores } from "../../test-utils";
import { EquipmentWidget } from "./EquipmentWidget";
import {
  appliance,
  awning,
  button,
  dimmable,
  door,
  energyMeter,
  equipmentWidget,
  gate,
  heater,
  light,
  plug,
  poolCover,
  poolPump,
  sensor,
  shutter,
  thermostat,
  vmc,
  waterHeater,
  waterValve,
} from "./tile-fixtures";
import type { EquipmentWithDetails, DashboardWidget } from "../../types";

afterEach(() => {
  cleanup();
  resetStores();
  vi.useRealTimers();
});

/** The text a tile shows, without the drawing (the meter's icon writes "kWh" inside its SVG). */
const shown = (container: Element) => {
  const copy = container.cloneNode(true) as Element;
  copy.querySelectorAll("svg").forEach((svg) => svg.remove());
  return copy.textContent ?? "";
};
const flat = (text: string | null) => (text ?? "").replace(/[\u202f\u00a0]/g, " ");
const rangeOf = (container: Element) =>
  container.querySelector("input[type='range']") as HTMLInputElement;

function show(
  equipment: EquipmentWithDetails,
  widget: DashboardWidget = equipmentWidget("w", equipment.id),
  execute = vi.fn(async () => {}),
) {
  const view = render(
    <EquipmentWidget widget={widget} equipment={equipment} onExecuteOrder={execute} />,
  );
  return { execute, ...view };
}

describe("a light tile", () => {
  it("toggles on a click of the tile", async () => {
    const { execute } = show(light("l", "Lamp", "z", false));
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("toggles on its button, once (the click does not reach the tile as well)", async () => {
    const { execute } = show(light("l", "Lamp", "z", false));
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("drives its on/off order, not a yes/no setting listed before it", async () => {
    const lamp = light("l", "Lamp", "z", false);
    const lock = orderBinding("l", "child_lock", "boolean");
    lamp.orderBindings = [lock, ...lamp.orderBindings];
    const { execute } = show(lamp);
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "ON"));
    expect(execute).toHaveBeenCalledTimes(1);
  });

  it("sends OFF for a light that is on, and does not toggle in edit mode", async () => {
    const execute = vi.fn(async () => {});
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={light("l", "Lamp", "z", true)}
        onExecuteOrder={execute}
        editMode
      />,
    );
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    expect(execute).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("l", "state", "OFF"));
  });

  it("a dimmable's slider sends the brightness on release only", async () => {
    const { execute, container } = show(dimmable());
    expect(flat(container.textContent)).toContain("50");
    const range = rangeOf(container);
    fireEvent.input(range, { target: { value: "200" } });
    expect(execute).not.toHaveBeenCalled();
    fireEvent.mouseUp(range);
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("m", "brightness", 200));
  });

  it("a disabled light has no button and no tile action", () => {
    const { execute } = show(light("l", "Lamp", "z", false, { enabled: false }));
    expect(screen.queryByTitle("Turn on")).toBeNull();
    fireEvent.click(screen.getByText("Lamp").closest(".card")!);
    expect(execute).not.toHaveBeenCalled();
  });
});

describe("a shutter tile", () => {
  it("shows its position and sends open, stop and close", async () => {
    const { execute, container } = show(shutter());
    expect(flat(container.textContent)).toContain("40");
    for (const [title, calls] of [
      ["Open", 1],
      ["Stop", 2],
      ["Close", 3],
    ] as const) {
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(execute).toHaveBeenCalledTimes(calls));
      await vi.waitFor(() =>
        expect((screen.getByTitle(title) as HTMLButtonElement).disabled).toBe(false),
      );
    }
    expect(execute.mock.calls).toEqual([
      ["sh", "state", "OPEN"],
      ["sh", "state", "STOP"],
      ["sh", "state", "CLOSE"],
    ]);
  });

  it("has no Stop when the shutter cannot stop", () => {
    show(shutter("sh", "Shutter", "z", 40, ["OPEN", "CLOSE"]));
    expect(screen.getByTitle("Open")).toBeTruthy();
    expect(screen.queryByTitle("Stop")).toBeNull();
  });
});

describe("a thermostat tile", () => {
  it("shows the temperature and the stepper sends the setpoint once", async () => {
    vi.useFakeTimers();
    const { execute } = show(thermostat());
    expect(flat(document.body.textContent)).toContain("20.5");
    fireEvent.click(screen.getByLabelText("Raise the setpoint"));
    await vi.advanceTimersByTimeAsync(5000);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith("th", "setpoint", 21.5);
  });
});

describe("a sensor tile", () => {
  it("shows every value, then only the chosen ones, in the chosen order", () => {
    const eq = sensor("s", "Climate", "z");
    const { unmount } = show(eq);
    let text = flat(document.body.textContent);
    expect(text).toContain("12.6");
    expect(text).toContain("59");
    unmount();
    show(eq, equipmentWidget("w", "s", { config: { visibleBindings: ["humidity"] } }));
    text = flat(document.body.textContent);
    expect(text).toContain("59");
    expect(text).not.toContain("12.6");
  });
});

describe("a button tile (Sowel's isSensor: sensor, button or weather)", () => {
  it("is the sensor tile: its last action, no control", () => {
    const { container } = show(button());
    expect(container.textContent).toContain("single");
    expect(within(container as HTMLElement).queryByRole("button")).toBeNull();
    // The sensor tile's drawing, not the generic tile's raw value.
    expect(container.querySelector("svg")).not.toBeNull();
    expect(container.querySelector(".tabular-nums.text-body.text-text-secondary")).toBeNull();
  });
});

describe("the empty value, an en dash as Sowel's", () => {
  it("a shutter with no position shows an en dash beside its drawing", () => {
    const eq = shutter("sh", "Shutter", "z", 40);
    eq.dataBindings[0].value = null;
    const { container } = show(eq);
    expect(container.textContent).toContain("\u2013");
  });

  it("a thermostat with no temperature shows an en dash", () => {
    const eq = thermostat("th", "Heating", "z");
    eq.dataBindings[0].value = null;
    const { container } = show(eq);
    expect(container.textContent).toContain("\u2013");
  });
});

describe("a switch tile (Sowel's switch presentation)", () => {
  it("shows its state and toggles through the state order", async () => {
    const { execute } = show(plug("p", "Plug", "z", false));
    expect(screen.getByText("Off")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("p", "state", "ON"));
  });

  it("reads On when the plug is on, and sends OFF", async () => {
    const { execute } = show(plug("p", "Plug", "z", true));
    expect(screen.getByText("On")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("p", "state", "OFF"));
  });
});

describe("the pinned tiles of spec 084", () => {
  it("a water heater shows On, its water temperature and power, and sends OFF", async () => {
    const { execute, container } = show(
      waterHeater("w", "Boiler", "z", true, { waterTemperature: 56, power: 1500 }),
    );
    expect(screen.getByText("On")).toBeTruthy();
    expect(flat(container.textContent)).toContain("56");
    expect(flat(container.textContent)).toContain("1.5 kW");
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("w", "state", "OFF"));
  });

  it("a water valve shows Open or Closed and sends the order of its toggle", async () => {
    const closed = show(waterValve("v", "Garden valve", "z", false));
    expect(screen.getByText("Closed")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(closed.execute).toHaveBeenCalledWith("v", "state", "ON"));
    cleanup();
    show(waterValve("v", "Garden valve", "z", true));
    expect(screen.getByText("Open")).toBeTruthy();
  });

  it("a heater shows its mode; a tap in eco sends comfort (OFF), from unknown sends comfort too", async () => {
    const eco = show(heater("h", "Radiator", "z", true));
    expect(screen.getByText("Eco")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(eco.execute).toHaveBeenCalledWith("h", "state", "OFF"));
    cleanup();
    const unknown = show(heater("h", "Radiator", "z", null));
    expect(screen.getByText("Unknown")).toBeTruthy();
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(unknown.execute).toHaveBeenCalledWith("h", "state", "OFF"));
  });
});

describe("the energy meter and appliance tiles of spec 091", () => {
  it("an energy meter shows its power, and no energy figure whatever `energy` holds", () => {
    const small = show(energyMeter("m", "Meter", "z", 1257, { energy: 12 }));
    expect(flat(small.container.textContent)).toContain("1.3 kW");
    const smallHtml = small.container.innerHTML;
    cleanup();
    const big = show(energyMeter("m", "Meter", "z", 1257, { energy: 12000 }));
    expect(big.container.innerHTML).toBe(smallHtml);
    expect(shown(big.container)).not.toMatch(/Wh/);
  });

  it("a main meter and a production meter show their power too; production in the success colour", () => {
    show(energyMeter("m", "Main", "z", 850, { type: "main_energy_meter" }));
    expect(screen.getByText("850 W").className).not.toContain("text-success");
    cleanup();
    show(energyMeter("p", "Solar", "z", 850, { type: "energy_production_meter" }));
    expect(screen.getByText("850 W").className).toContain("text-success");
  });

  it("a meter with no power binding, a boolean power or no energy shows a dash", () => {
    const none = show(energyMeter("m", "Meter", "z", null, { energy: 3 }));
    expect(screen.getByText("–")).toBeTruthy();
    none.unmount();
    const bool = show(energyMeter("m", "Meter", "z", true));
    expect(screen.getByText("–")).toBeTruthy();
    expect(flat(bool.container.textContent)).not.toContain(" W");
  });

  it("a stale power shows a dash and its age", () => {
    const old = new Date(Date.now() - 3 * 3600_000).toISOString();
    const { container } = show(energyMeter("m", "Meter", "z", 1257, { updatedAt: old }));
    expect(shown(container)).not.toContain("kW");
    expect(screen.getByText("–")).toBeTruthy();
    // The tests have no translator: the key of the age shows (hours here).
    expect(shown(container)).toContain("reading.age.hours");
  });

  it("the API's stale flag withholds the figure too", () => {
    const { container } = show(
      energyMeter("m", "Meter", "z", 1257, { updatedAt: new Date().toISOString(), stale: true }),
    );
    expect(shown(container)).not.toContain("kW");
    expect(screen.getByText("–")).toBeTruthy();
  });

  it("an appliance is on from a power of 1 W and up, off below, and a boolean power decides", () => {
    show(appliance("a", "Washer", "z", { power: 1257 }));
    expect(screen.getByText("On")).toBeTruthy();
    expect(screen.getByText("1.3 kW")).toBeTruthy();
    cleanup();
    show(appliance("a", "Washer", "z", { power: 0.4 }));
    expect(screen.getByText("Off")).toBeTruthy();
    cleanup();
    show(appliance("a", "Washer", "z", { power: true }));
    expect(screen.getByText("On")).toBeTruthy();
  });

  it("an appliance with a string state shows its label", () => {
    show(appliance("a", "Washer", "z", { power: 500, state: "running" }));
    expect(screen.getByText("Running")).toBeTruthy();
  });

  it("neither tile has a control", () => {
    show(energyMeter("m", "Meter", "z", 100));
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("the awning tile (spec 091)", () => {
  it("says retracted, a percentage, deployed or a dash by its position", () => {
    for (const [position, words] of [
      [0, "Retracted"],
      [50, "50"],
      [100, "Deployed"],
      [null, "\u2013"],
    ] as const) {
      const { container } = show(awning("aw", "Awning", "z", position));
      expect(shown(container)).toContain(words);
      cleanup();
    }
  });

  it("sends OPEN on the retract button, CLOSE on the extend button and STOP on the stop", async () => {
    for (const [title, value] of [
      ["Retract", "OPEN"],
      ["Extend", "CLOSE"],
      ["Stop", "STOP"],
    ]) {
      const { execute } = show(awning());
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("aw", "state", value));
      cleanup();
    }
  });

  it("has no stop button when the order's enum has none, and no button with no order", () => {
    show(awning("aw", "Awning", "z", 50, ["OPEN", "CLOSE"]));
    expect(screen.queryByTitle("Stop")).toBeNull();
    expect(screen.getByTitle("Retract")).toBeTruthy();
    cleanup();
    show(awning("aw", "Awning", "z", 50, undefined, false));
    expect(screen.queryByTitle("Retract")).toBeNull();
    expect(screen.queryByTitle("Extend")).toBeNull();
  });

  it("draws its own awning drawing, not the shutter's", () => {
    const { container: awningTile } = show(awning("aw", "Awning", "z", 100));
    const awningSvg = awningTile.querySelector("svg")!.outerHTML.replace(/id="[^"]*"/g, "");
    cleanup();
    const { container: shutterTile } = show(shutter("sh", "Shutter", "z", 100));
    const shutterSvg = shutterTile.querySelector("svg")!.outerHTML.replace(/id="[^"]*"/g, "");
    expect(awningSvg).not.toEqual(shutterSvg);
  });
});

describe("the door tile (spec 091)", () => {
  it("shows the pill of a word: moving, fault, open, closed", () => {
    for (const [word, label] of [
      ["CLOSING", "Moving"],
      ["FAULT", "Fault"],
      ["OPEN", "Open"],
      ["closed", "Closed"],
    ] as const) {
      const { container } = show(door("do", "Garage door", "z", { word }));
      expect(shown(container)).toContain(label);
      cleanup();
    }
  });

  it("shows open for a position of 100 with no word, and a dash with neither", () => {
    const { container } = show(door("do", "Garage door", "z", { position: 100 }));
    expect(shown(container)).toContain("Open");
    cleanup();
    const { container: empty } = show(door("do", "Garage door", "z", {}));
    expect(shown(empty)).toContain("\u2013");
  });

  it("has the shutter's three buttons titled open and close", async () => {
    for (const [title, value] of [
      ["Open", "OPEN"],
      ["Close", "CLOSE"],
    ]) {
      const { execute } = show(door("do", "Garage door", "z", { position: 0 }));
      expect(screen.getByTitle("Stop")).toBeTruthy();
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("do", "state", value));
      cleanup();
    }
  });
});

describe("the gate tile (spec 091)", () => {
  it("says open, closed or unknown, and its button names the press", () => {
    for (const [state, pill, button] of [
      ["closed", "Closed", "Open"],
      ["open", "Open", "Close"],
      ["unknown", "Unknown state", "Operate"],
    ] as const) {
      const { container } = show(gate("ga", "Gate", "z", state));
      expect(shown(container)).toContain(pill);
      expect(screen.getByRole("button", { name: button })).toBeTruthy();
      cleanup();
    }
  });

  it("sends the command with no value, from the button and from the tile", async () => {
    const { execute } = show(gate());
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("ga", "command", null));
    expect(execute).toHaveBeenCalledTimes(1);
    cleanup();
    const tile = show(gate());
    fireEvent.click(screen.getByText("Gate").closest(".card")!);
    await vi.waitFor(() => expect(tile.execute).toHaveBeenCalledWith("ga", "command", null));
  });

  it("has no button and no tap for a disabled gate, an enum command or no order", () => {
    for (const eq of [
      gate("ga", "Gate", "z", "closed", { enabled: false }),
      gate("ga", "Gate", "z", "closed", { orderType: "enum" }),
      gate("ga", "Gate", "z", "closed", { orderType: null }),
    ]) {
      const { execute, container } = show(eq);
      expect(screen.queryByRole("button")).toBeNull();
      expect(shown(container)).toContain("Closed");
      fireEvent.click(screen.getByText("Gate").closest(".card")!);
      expect(execute).not.toHaveBeenCalled();
      cleanup();
    }
  });
});

describe("the pool pump tile (spec 091)", () => {
  it("says on or off and toggles its relay with the order's on and off values", async () => {
    const { container, execute } = show(poolPump("pp", "Pump", "z", false));
    expect(shown(container)).toContain("Off");
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("pp", "state", "ON"));
    cleanup();
    const on = show(poolPump("pp", "Pump", "z", true));
    expect(shown(on.container)).toContain("On");
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() => expect(on.execute).toHaveBeenCalledWith("pp", "state", "OFF"));
  });

  it("has no toggle without an order", () => {
    show(poolPump("pp", "Pump", "z", true, false));
    expect(screen.queryByTitle("Turn off")).toBeNull();
  });
});

describe("the pool cover tile (spec 091)", () => {
  it("says closed, a percentage, open or a dash by its position", () => {
    for (const [position, words] of [
      [0, "Closed"],
      [40, "40"],
      [100, "Open"],
      [null, "\u2013"],
    ] as const) {
      const { container } = show(poolCover("pc", "Cover", "z", position));
      expect(shown(container)).toContain(words);
      cleanup();
    }
  });

  it("sends OPEN, STOP and CLOSE with its three buttons", async () => {
    for (const [title, value] of [
      ["Open", "OPEN"],
      ["Stop", "STOP"],
      ["Close", "CLOSE"],
    ]) {
      const { execute } = show(poolCover());
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("pc", "state", value));
      cleanup();
    }
  });

  it("hides stop when the order's enum has none", () => {
    show(poolCover("pc", "Cover", "z", 40, ["OPEN", "CLOSE"]));
    expect(screen.queryByTitle("Stop")).toBeNull();
  });
});

describe("a pinned tile of each type of spec 091 is the type's own, not the generic one", () => {
  it("shows a tile that is not the 'no data' generic", () => {
    for (const eq of [
      awning(),
      door("do", "Door", "z", { position: 0 }),
      gate(),
      poolPump(),
      poolCover(),
      energyMeter(),
      appliance("ap", "Washer", "z", { power: 10 }),
    ]) {
      const { container } = show(eq);
      expect(shown(container), eq.type).not.toContain("No data");
      expect(container.querySelector("svg"), eq.type).not.toBeNull();
      cleanup();
    }
  });
});

describe("the generic tile", () => {
  it("an equipment whose type is not served gets the generic tile", () => {
    const vmc = equipmentOf("h", "Screen", "display", "z", {
      dataBindings: [dataBinding("power", "power", 1500, { equipmentId: "h", unit: "W" })],
    });
    const { container } = show(vmc);
    expect(screen.getByText("Screen")).toBeTruthy();
    expect(flat(container.textContent)).toContain("1.5 kW");
    expect(within(container as HTMLElement).queryByRole("button")).toBeNull();
  });

  it("says so when there is no data", () => {
    show(equipmentOf("x", "Empty", "display", "z"));
    expect(screen.getByText("No data")).toBeTruthy();
  });
});

describe("a ventilation tile (spec 094)", () => {
  it("shows a fan, the speed word and one button per speed, and sends one speed order", async () => {
    const { execute, container } = show(vmc("vm", "Ventilation", "z", false, true));
    expect(screen.getByText("Ventilation")).toBeTruthy();
    // The pill and the lit button both say V2.
    expect(screen.getAllByText("V2").length).toBe(2);
    expect(container.querySelector("svg.lucide-fan")).not.toBeNull();
    expect(Array.from(container.querySelectorAll("button")).map((b) => b.textContent)).toEqual([
      "Off",
      "V1",
      "V2",
    ]);
    fireEvent.click(screen.getByRole("button", { name: "V1" }));
    await vi.waitFor(() => expect(execute).toHaveBeenCalledWith("vm", "speed", "v1"));
  });

  it("reads Off when no relay is on, V1 for the low one, and the primary colour only while running", () => {
    const off = show(vmc("vm", "Ventilation", "z", false, false));
    expect(off.container.querySelector("svg.lucide-fan")!.getAttribute("class")).toContain(
      "text-text-tertiary",
    );
    cleanup();
    const v1 = show(vmc("vm", "Ventilation", "z", true, false));
    expect(v1.container.querySelector("svg.lucide-fan")!.getAttribute("class")).toContain(
      "text-primary",
    );
    expect(screen.getAllByText("V1").length).toBe(2);
  });

  it("with no data at all shows Off and no pill lit; a disabled one has no control", () => {
    show(vmc("vm", "Ventilation", "z", null, "absent"));
    expect(screen.getByRole("button", { name: "Off" }).getAttribute("aria-pressed")).toBe("false");
    cleanup();
    const disabled = show(vmc("vm", "Ventilation", "z", false, false, { enabled: false }));
    expect(disabled.container.querySelectorAll("button").length).toBe(0);
  });

  it("a one-relay ventilation offers Off and On only", () => {
    const { container } = show(vmc("vm", "Ventilation", "z", true, "absent"));
    expect(Array.from(container.querySelectorAll("button")).map((b) => b.textContent)).toEqual([
      "Off",
      "On",
    ]);
  });

  it("an offline ventilation shows the offline tile, no speed", () => {
    show(vmc("vm", "Ventilation", "z", true, false, { status: "offline" }));
    expect(screen.queryByText("V1")).toBeNull();
    expect(screen.getByText("Disconnected")).toBeTruthy();
  });
});

describe("an offline equipment", () => {
  it("shows the badge and no last value, as Sowel's offline tile", () => {
    const { container } = show(sensor("s", "Climate", "z", { status: "offline" }));
    expect(screen.getByText("Climate")).toBeTruthy();
    expect(screen.getByText("Disconnected")).toBeTruthy();
    expect(flat(container.textContent)).not.toContain("12.6");
  });
});

describe("the tile's title", () => {
  it("links to the equipment's page, and a manual label replaces the name and the zone line", () => {
    const eq = light("l", "Lamp", "z", false);
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l", { label: "Reading lamp" })}
        equipment={eq}
        equipmentZone="Kitchen"
        onExecuteOrder={vi.fn()}
      />,
    );
    const link = screen.getByText("Reading lamp").closest("a")!;
    // `?from=dashboard`: the equipment page's Back returns here (Sowel's equipmentLinkState).
    expect(link.getAttribute("href")).toBe("#/equipments/l?from=dashboard");
    expect(screen.queryByText("Kitchen")).toBeNull();
    cleanup();
    render(
      <EquipmentWidget
        widget={equipmentWidget("w", "l")}
        equipment={eq}
        equipmentZone="Kitchen"
        onExecuteOrder={vi.fn()}
      />,
    );
    expect(screen.getByText("Kitchen")).toBeTruthy();
  });
});

// Spec 126: a thermostat with its own on/off, its order under `power` and its reading under `state`.
describe("a thermostat that is on", () => {
  it("offers Turn off and sends the power off", () => {
    const on = thermostat("th", "Heating", "z");
    on.dataBindings.push(dataBinding("state", "on_off_state", true, { equipmentId: "th" }));
    on.orderBindings.push(orderBinding("th", "power", "boolean", { category: "toggle_power" }));
    const { execute } = show(on);
    fireEvent.click(screen.getByTitle("Turn off"));
    expect(execute).toHaveBeenCalledWith("th", "power", false);
  });
});
