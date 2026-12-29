// The zone tiles (spec 075, Sowel's ZoneWidget cut to lights, shutters, heating and sensors): the
// counts and the means over the zone and its sub-zones, the zone orders each control sends.
import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  dataBinding,
  equipment as equipmentOf,
  mockApi,
  orderBinding,
  resetStores,
  zone,
} from "../../test-utils";
import { ZoneWidget } from "./ZoneWidget";
import { dimmable, light, sensor, shutter, thermostat, zoneWidget } from "./tile-fixtures";
import type { EquipmentWithDetails, WidgetFamily } from "../../types";

afterEach(() => {
  cleanup();
  resetStores();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** A thermostat its zone can switch: it has an order of category `toggle_power`. */
const switched = (id: string, name: string, zoneId: string) => {
  const th = thermostat(id, name, zoneId);
  th.orderBindings.push(orderBinding(id, "power", "boolean", { category: "toggle_power" }));
  return th;
};
/** A detector whose reading is this. */
const detector = (id: string, category: "smoke" | "water_leak", value: unknown, extra = {}) =>
  equipmentOf(id, id, "sensor", "z", {
    dataBindings: [dataBinding(category, category, value, { equipmentId: id })],
    ...extra,
  });

const flat = (text: string | null) => (text ?? "").replace(/[\u202f\u00a0]/g, " ");
const rangeOf = (container: Element) =>
  container.querySelector("input[type='range']") as HTMLInputElement;
// The room and, under it, a sub-room: a tile counts both.
const room = zone("z", "Living room", [zone("sub", "Corner", [], "z")], "root");

function orderRoutes(keys: string[]) {
  return Object.fromEntries(
    keys.map((k) => [`POST /api/v1/zones/z/orders/${k}`, { body: { executed: 1, errors: 0 } }]),
  );
}

function show(family: WidgetFamily, equipments: EquipmentWithDetails[]) {
  return render(
    <ZoneWidget
      widget={zoneWidget("w", "z", family)}
      zone={room}
      zoneLabel="Living room"
      equipments={equipments}
    />,
  );
}

describe("the lights tile", () => {
  it("counts the lights on over the total, sub-zone included, and sends All on and All off", async () => {
    const api = mockApi(orderRoutes(["allLightsOn", "allLightsOff"]));
    show("lights", [
      light("a", "A", "z", true),
      light("b", "B", "z", true),
      light("c", "C", "sub", false),
      light("far", "Far", "elsewhere", true), // another room: not counted
    ]);
    expect(screen.getByText("2/3")).toBeTruthy();
    fireEvent.click(screen.getByTitle("All lights on"));
    await vi.waitFor(() => expect(api.count("POST /api/v1/zones/z/orders/allLightsOn")).toBe(1));
    await vi.waitFor(() =>
      expect((screen.getByTitle("All lights off") as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(screen.getByTitle("All lights off"));
    await vi.waitFor(() => expect(api.count("POST /api/v1/zones/z/orders/allLightsOff")).toBe(1));
  });

  it("offers the brightness slider when every light is dimmable, and sends the mean's order", async () => {
    const api = mockApi(orderRoutes(["allLightsBrightness"]));
    const { container } = show("lights", [dimmable("a", "A", "z"), dimmable("b", "B", "sub")]);
    const range = rangeOf(container);
    expect(range).toBeTruthy();
    expect(flat(container.textContent)).toContain("50");
    fireEvent.input(range, { target: { value: "200" } });
    fireEvent.mouseUp(range);
    await vi.waitFor(() =>
      expect(api.count("POST /api/v1/zones/z/orders/allLightsBrightness")).toBe(1),
    );
    expect(api.calls.find((c) => c.key.endsWith("allLightsBrightness"))!.body).toEqual({
      value: 200,
    });
  });

  it("has no slider when one light is not dimmable", () => {
    const { container } = show("lights", [dimmable("a", "A", "z"), light("b", "B", "z", true)]);
    expect(rangeOf(container)).toBeNull();
    expect(screen.getByText("2/2")).toBeTruthy();
  });
});

describe("the shutters tile", () => {
  it("shows the mean position and sends open, stop and close all", async () => {
    const api = mockApi(orderRoutes(["allShuttersOpen", "allShuttersStop", "allShuttersClose"]));
    const { container } = show("shutters", [
      shutter("a", "A", "z", 20),
      shutter("b", "B", "sub", 60),
    ]);
    expect(flat(container.textContent)).toContain("40");
    for (const [title, key] of [
      ["Open all shutters", "allShuttersOpen"],
      ["Stop", "allShuttersStop"],
      ["Close all shutters", "allShuttersClose"],
    ] as const) {
      await vi.waitFor(() =>
        expect((screen.getByTitle(title) as HTMLButtonElement).disabled).toBe(false),
      );
      fireEvent.click(screen.getByTitle(title));
      await vi.waitFor(() => expect(api.count(`POST /api/v1/zones/z/orders/${key}`)).toBe(1));
    }
  });

  it("shows Stop only when every shutter can stop", () => {
    show("shutters", [shutter("a", "A", "z", 20), shutter("b", "B", "z", 60, ["OPEN", "CLOSE"])]);
    expect(screen.getByTitle("Open all shutters")).toBeTruthy();
    expect(screen.queryByTitle("Stop")).toBeNull();
  });
});

describe("the heating tile", () => {
  it("shows the mean temperature and sends power on and off", async () => {
    const api = mockApi(orderRoutes(["allThermostatsPowerOn", "allThermostatsPowerOff"]));
    const warm = switched("a", "A", "z");
    const cold = thermostat("b", "B", "sub", {
      dataBindings: [
        ...thermostat("b", "B", "sub").dataBindings.filter((b) => b.alias !== "temperature"),
        { ...thermostat("b", "B", "sub").dataBindings[0], value: 18.5 },
      ],
    });
    const { container } = show("heating", [warm, cold]);
    expect(flat(container.textContent)).toContain("19.5");
    fireEvent.click(screen.getByTitle("Turn on"));
    await vi.waitFor(() =>
      expect(api.count("POST /api/v1/zones/z/orders/allThermostatsPowerOn")).toBe(1),
    );
  });

  it("sends the power off order when a thermostat is on", async () => {
    const api = mockApi(orderRoutes(["allThermostatsPowerOff"]));
    const on = switched("a", "A", "z");
    on.dataBindings.push({
      ...on.dataBindings[0],
      id: "db-state",
      alias: "state",
      category: "on_off_state",
      type: "boolean",
      value: true,
    });
    show("heating", [on]);
    fireEvent.click(screen.getByTitle("Turn off"));
    await vi.waitFor(() =>
      expect(api.count("POST /api/v1/zones/z/orders/allThermostatsPowerOff")).toBe(1),
    );
  });

  it("offers no Turn on when no thermostat has an order that switches it", () => {
    const { container } = show("heating", [thermostat("a", "A", "z")]);
    expect(flat(container.textContent)).toContain("20.5");
    expect(screen.queryByTitle("Turn on")).toBeNull();
    expect(screen.queryByTitle("Turn off")).toBeNull();
  });

  it("offers no Turn on for a plug's relay bound beside a thermostat, under state", () => {
    const th = thermostat("a", "A", "z");
    th.orderBindings.push(orderBinding("a", "state", "boolean", { category: "toggle_power" }));
    show("heating", [th]);
    expect(screen.queryByTitle("Turn on")).toBeNull();
    expect(screen.queryByTitle("Turn off")).toBeNull();
  });

  it("offers no Turn on for a plug's relay bound by hand under power: the zone does not reach it", () => {
    const th = thermostat("a", "A", "z");
    th.orderBindings.push(
      orderBinding("a", "power", "boolean", { category: "toggle_power", deviceId: "plug" }),
    );
    show("heating", [th]);
    expect(screen.queryByTitle("Turn on")).toBeNull();
    expect(screen.queryByTitle("Turn off")).toBeNull();
  });

  it("the setpoint stepper sends the zone's setpoint once", async () => {
    vi.useFakeTimers();
    const api = mockApi(orderRoutes(["allThermostatsSetpoint"]));
    show("heating", [thermostat("a", "A", "z"), thermostat("b", "B", "sub")]);
    fireEvent.click(screen.getByLabelText("Raise the setpoint"));
    await vi.advanceTimersByTimeAsync(5000);
    expect(api.count("POST /api/v1/zones/z/orders/allThermostatsSetpoint")).toBe(1);
    expect(api.calls.find((c) => c.key.endsWith("allThermostatsSetpoint"))!.body).toEqual({
      value: 21.5,
    });
  });
});

describe("the sensors tile", () => {
  it("shows the aggregated temperature and humidity", () => {
    const { container } = show("sensors", [sensor("a", "A", "z"), sensor("b", "B", "sub")]);
    const text = flat(container.textContent);
    expect(text).toContain("12.6");
    expect(text).toContain("59");
  });

  it("tells a smoke alert, then a leak, before the values", () => {
    const { container } = show("sensors", [
      sensor("a", "A", "z"),
      detector("leak", "water_leak", true),
      detector("smoke", "smoke", true),
    ]);
    const text = flat(container.textContent);
    expect(text.indexOf("Smoke")).toBeGreaterThan(-1);
    expect(text.indexOf("Smoke")).toBeLessThan(text.indexOf("Water leak"));
    expect(text.indexOf("Water leak")).toBeLessThan(text.indexOf("12.6"));
    expect(container.querySelector("svg")!.getAttribute("class")).toContain("text-error");
  });

  it("a detector alone tells its alert, not a dash", () => {
    const { container } = show("sensors", [detector("smoke", "smoke", true)]);
    expect(flat(container.textContent)).toContain("Smoke");
    expect(container.textContent).not.toContain("\u2013");
  });

  it.each([
    ["all is well", false, {}],
    ["it never reported", null, {}],
    ["it is offline", true, { status: "offline" }],
  ] as const)("tells no alert when %s", (_, value, extra) => {
    const { container } = show("sensors", [detector("smoke", "smoke", value, extra)]);
    expect(container.textContent).not.toContain("Smoke");
    expect(container.querySelector("svg")!.getAttribute("class")).not.toContain("text-error");
  });
});

describe("a zone with nothing of the family", () => {
  it.each(["lights", "shutters", "heating", "sensors"] as const)(
    "%s: says there is no equipment, with no control",
    (family) => {
      const { container } = show(family, [
        equipmentOf("x", "Other", "button", "z"),
        light("far", "Far", "elsewhere", true),
      ]);
      expect(screen.getByText("No equipments")).toBeTruthy();
      expect(container.querySelector("button")).toBeNull();
    },
  );
});
