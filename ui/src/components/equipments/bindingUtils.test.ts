import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../../api/client";
import { dataBinding, deviceWithData, fixtures, mockApi } from "../../test-utils";
import type { DataCategory, DataType, OrderBindingWithDetails } from "../../types";
import { orderBinding as orderBindingOf } from "../../test-utils";
import {
  applyBindingPlan,
  computeBindingPlan,
  computeMissingBindings,
  readingsOfOthers,
  countPlanned,
  deviceDataBindings,
  fetchDevices,
  removeAllBindings,
} from "./bindingUtils";
import { isRelevantData, isRelevantOrder } from "../../lib/equipment-contracts";

afterEach(() => vi.unstubAllGlobals());

const summary = (plan: ReturnType<typeof computeBindingPlan>) =>
  plan.map((b) => `${b.kind}:${b.key}>${b.alias}`);

describe("computeBindingPlan", () => {
  it("binds the ZBMINIR2's state data and order under state for a light", () => {
    const plan = computeBindingPlan([fixtures.zbminir2()], "light_onoff");
    expect(summary(plan)).toEqual(["data:state>state", "order:state>state"]);
    expect(plan[0]).toMatchObject({
      deviceId: "zb",
      sourceId: "zb-state",
      category: "on_off_state",
    });
    expect(plan[1].sourceId).toBe("zb-o-state");
  });

  it("binds the TH01's temperature, humidity and battery for a sensor, not its voltage", () => {
    expect(summary(computeBindingPlan([fixtures.th01()], "sensor"))).toEqual([
      "data:temperature>temperature",
      "data:humidity>humidity",
      "data:battery>battery",
    ]);
  });

  it("names the second battery battery_2 when the TH01 and the MS01 are one sensor", () => {
    expect(summary(computeBindingPlan([fixtures.th01(), fixtures.ms01()], "sensor"))).toEqual([
      "data:temperature>temperature",
      "data:humidity>humidity",
      "data:battery>battery",
      "data:occupancy>occupancy",
      "data:battery>battery_2",
    ]);
  });

  it("binds a dimmable bulb's state and brightness, data and orders", () => {
    expect(summary(computeBindingPlan([fixtures.bulb()], "light_dimmable"))).toEqual([
      "data:state>state",
      "data:brightness>brightness",
      "order:state>state",
      "order:brightness>brightness",
    ]);
  });

  it("binds a colour bulb's state, brightness and colour temperature for light_color", () => {
    expect(summary(computeBindingPlan([fixtures.colorBulb()], "light_color"))).toEqual([
      "data:state>state",
      "data:brightness>brightness",
      "data:color_temp>color_temp",
      "order:state>state",
      "order:brightness>brightness",
      "order:color_temp>color_temp",
    ]);
  });

  it("binds a thermostat's data by category and every order", () => {
    const thermostat = deviceWithData(
      "t",
      "Thermostat",
      [
        ["targetTemperature", "setpoint"],
        ["insideTemperature", "temperature"],
        ["power", "power", "boolean"],
      ],
      {},
      [
        { key: "power_switch", category: "toggle_power" },
        { key: "eco", category: "generic" as never },
      ],
    );
    expect(summary(computeBindingPlan([thermostat], "thermostat"))).toEqual([
      "data:targetTemperature>setpoint",
      "data:insideTemperature>temperature",
      "data:power>state",
      "order:power_switch>power",
      "order:eco>eco",
    ]);
  });

  it("keeps a plug's relay under state on a thermostat, its own on/off under power", () => {
    const relay = deviceWithData("r", "Relay", [["state", "on_off_state", "boolean"]], {}, [
      { key: "state", category: "toggle_power" },
    ]);
    const thermostat = deviceWithData("t", "Thermostat", [["setpoint", "setpoint"]], {}, [
      { key: "power", category: "toggle_power" },
    ]);
    const orders = computeBindingPlan([thermostat, relay], "thermostat").filter(
      (b) => b.kind === "order",
    );
    expect(orders.map((b) => `${b.deviceId}:${b.alias}`)).toEqual(["t:power", "r:state"]);
  });

  it("binds on a thermostat the on/off reading of a thermostat device alone", () => {
    const relay = deviceWithData("r", "Relay", [["state", "on_off_state", "boolean"]], {}, [
      { key: "state", category: "toggle_power" },
    ]);
    const thermostat = deviceWithData(
      "t",
      "Thermostat",
      [
        ["setpoint", "setpoint"],
        ["state", "on_off_state", "boolean"],
      ],
      {},
      [{ key: "state", category: "toggle_power" }],
    );
    const plan = computeBindingPlan([relay, thermostat], "thermostat");
    expect(
      plan.filter((b) => b.kind === "data").map((b) => `${b.deviceId}:${b.key}>${b.alias}`),
    ).toEqual(["t:setpoint>setpoint", "t:state>state"]);
  });

  it("offers an existing thermostat no plug's reading among its missing bindings", () => {
    const relay = deviceWithData("r", "Relay", [["state", "on_off_state", "boolean"]], {}, [
      { key: "state", category: "toggle_power" },
    ]);
    // The relay's order is bound, as on a thermostat made before; its reading never was.
    const bound = [
      { ...orderBindingOf("e", "state", "boolean"), deviceOrderId: relay.orders![0].id },
    ];
    expect(computeMissingBindings([relay], "thermostat", [], bound)).toEqual([]);
  });

  it("gives an on/off order without a category the alias state by its key", () => {
    const relay = deviceWithData("r", "Relay", [["state", "generic"]], {}, [
      { key: "state", type: "enum", enumValues: ["ON", "OFF"] },
    ]);
    for (const type of ["light_onoff", "heater"]) {
      expect(summary(computeBindingPlan([relay], type))).toEqual([
        "data:state>state",
        "order:state>state",
      ]);
    }
    expect(summary(computeBindingPlan([relay], "water_heater"))).toEqual(["order:state>state"]);
  });

  it("binds a shutter's position and its orders", () => {
    const shutter = deviceWithData("s", "Shutter", [["position", "shutter_position"]], {}, [
      { key: "position", category: "set_shutter_position", type: "number" },
      { key: "move", category: "shutter_move", type: "enum" },
    ]);
    expect(summary(computeBindingPlan([shutter], "shutter"))).toEqual([
      "data:position>position",
      "order:position>position",
      "order:move>state",
    ]);
  });

  it("gives a button's action and battery, no order", () => {
    const button = deviceWithData("b", "Button", [
      ["action", "action"],
      ["battery", "battery"],
      ["voltage", "voltage"],
    ]);
    expect(summary(computeBindingPlan([button], "button"))).toEqual([
      "data:action>action",
      "data:battery>battery",
    ]);
  });

  it("gives an empty plan for a device with only voltage, whatever the type", () => {
    for (const type of ["light_onoff", "sensor", "shutter", "button", "switch", "thermostat"]) {
      expect(computeBindingPlan([fixtures.voltageOnly()], type)).toEqual([]);
    }
  });

  it("keeps 8 data of 9 for three TH01 in one sensor, and counts the 9", () => {
    const three = Array.from({ length: 3 }, (_, i) => fixtures.th01(`th${i}`));
    const plan = computeBindingPlan(three, "sensor");
    expect(plan).toHaveLength(8);
    expect(plan[6].alias).toBe("temperature_3");
    expect(countPlanned(three, "sensor")).toEqual({ data: 9, orders: 0 });
  });

  it("leaves out an alias past 32 characters, and does not let it take the name", () => {
    const key = "k".repeat(31);
    const devices = [0, 1].map((i) => deviceWithData(`d${i}`, `D${i}`, [[key, "temperature"]]));
    const plan = computeBindingPlan(devices, "sensor");
    expect(plan.map((b) => b.alias)).toEqual([key]);
  });

  it("numbers 30-character aliases, within 32 characters, up to the 8 an equipment may bind", () => {
    const key = "k".repeat(30);
    const devices = Array.from({ length: 11 }, (_, i) =>
      deviceWithData(`d${i}`, `D${i}`, [[key, "temperature"]]),
    );
    const aliases = computeBindingPlan(devices, "sensor").map((b) => b.alias);
    expect(aliases).toHaveLength(8);
    expect(aliases[7]).toBe(`${key}_8`);
    expect(aliases.slice(0, 3)).toEqual([key, `${key}_2`, `${key}_3`]);
  });

  it("follows the order the devices are given in", () => {
    const aliases = computeBindingPlan([fixtures.ms01(), fixtures.th01()], "sensor").map(
      (b) => b.alias,
    );
    expect(aliases).toEqual(["occupancy", "battery", "temperature", "humidity", "battery_2"]);
  });
});

describe("applyBindingPlan", () => {
  it("sends the data then the orders, one request after the previous answer", async () => {
    let inFlight = 0;
    let overlapped = false;
    const answer = async () => {
      inFlight++;
      if (inFlight > 1) overlapped = true;
      await new Promise((r) => setTimeout(r, 5));
      inFlight--;
      return { status: 201, body: {} };
    };
    const api = mockApi({
      "POST /api/v1/equipments/e/data-bindings": answer,
      "POST /api/v1/equipments/e/order-bindings": answer,
    });
    await applyBindingPlan("e", computeBindingPlan([fixtures.bulb()], "light_dimmable"));
    expect(api.calls).toEqual([
      {
        key: "POST /api/v1/equipments/e/data-bindings",
        body: { deviceDataId: "bulb-state", alias: "state" },
      },
      {
        key: "POST /api/v1/equipments/e/data-bindings",
        body: { deviceDataId: "bulb-brightness", alias: "brightness" },
      },
      {
        key: "POST /api/v1/equipments/e/order-bindings",
        body: { deviceOrderId: "bulb-o-state", alias: "state" },
      },
      {
        key: "POST /api/v1/equipments/e/order-bindings",
        body: { deviceOrderId: "bulb-o-brightness", alias: "brightness" },
      },
    ]);
    expect(overlapped).toBe(false);
  });

  it("stops at the first refusal and throws the API's text", async () => {
    const api = mockApi({
      "POST /api/v1/equipments/e/data-bindings": [
        { status: 201, body: {} },
        { status: 404, body: { error: "DeviceData not found: th-humidity" } },
      ],
    });
    const plan = computeBindingPlan([fixtures.th01()], "sensor");
    await expect(applyBindingPlan("e", plan)).rejects.toThrow(ApiError);
    expect(api.calls).toHaveLength(2);
  });
});

const orderBinding = (deviceOrderId: string, alias: string): OrderBindingWithDetails => ({
  id: `ob-${alias}`,
  equipmentId: "e",
  deviceOrderId,
  alias,
  deviceId: "zb",
  deviceName: "ZBMINIR2",
  key: alias,
  type: "enum",
});

describe("computeMissingBindings (spec 030, R6)", () => {
  it("offers a light's state data when its binding was removed, with the device data id", () => {
    const missing = computeMissingBindings(
      [fixtures.zbminir2()],
      "light_onoff",
      [],
      [orderBinding("zb-o-state", "state")],
    );
    expect(summary(missing)).toEqual(["data:state>state"]);
    expect(missing[0]).toMatchObject({ deviceId: "zb", sourceId: "zb-state" });
  });

  it("offers nothing when everything is bound", () => {
    const missing = computeMissingBindings(
      [fixtures.zbminir2()],
      "light_onoff",
      [dataBinding("state", "on_off_state", true, { deviceDataId: "zb-state" })],
      [orderBinding("zb-o-state", "state")],
    );
    expect(missing).toEqual([]);
  });

  it("names a second battery battery_2, unique against the aliases already bound", () => {
    const bound = [
      dataBinding("temperature", "temperature", 1, { deviceDataId: "th-temperature" }),
      dataBinding("humidity", "humidity", 1, { deviceDataId: "th-humidity" }),
      dataBinding("battery", "battery", 1, { deviceDataId: "th-battery" }),
      dataBinding("occupancy", "motion", true, { deviceDataId: "ms-occupancy" }),
    ];
    const missing = computeMissingBindings([fixtures.th01(), fixtures.ms01()], "sensor", bound, []);
    expect(summary(missing)).toEqual(["data:battery>battery_2"]);
    expect(missing[0].sourceId).toBe("ms-battery");
  });

  it("offers no data past the 8 an equipment may bind, the bound ones counted", () => {
    const bound = Array.from({ length: 8 }, (_, i) =>
      dataBinding(`x${i}`, "generic", 1, { deviceDataId: `other-${i}` }),
    );
    expect(computeMissingBindings([fixtures.th01()], "sensor", bound, [])).toEqual([]);
    expect(computeMissingBindings([fixtures.th01()], "sensor", bound.slice(0, 6), [])).toHaveLength(
      2,
    );
  });

  it("offers nothing for a type without binding rules", () => {
    expect(computeMissingBindings([fixtures.zbminir2()], "door", [], [])).toEqual([]);
  });
});

describe("fetchDevices", () => {
  it("reads the devices one after the other and skips the one that cannot be read", async () => {
    let inFlight = 0;
    let overlapped = false;
    const answer =
      (body: unknown, status = 200) =>
      async () => {
        inFlight++;
        if (inFlight > 1) overlapped = true;
        await new Promise((r) => setTimeout(r, 5));
        inFlight--;
        return { status, body };
      };
    const api = mockApi({
      "GET /api/v1/devices/a": answer(fixtures.th01("a")),
      "GET /api/v1/devices/b": answer({ error: "boom" }, 500),
      "GET /api/v1/devices/c": answer(fixtures.ms01("c")),
    });
    const devices = await fetchDevices(["a", "b", "c"]);
    expect(devices.map((d) => d.id)).toEqual(["a", "c"]);
    expect(api.calls.map((c) => c.key)).toEqual([
      "GET /api/v1/devices/a",
      "GET /api/v1/devices/b",
      "GET /api/v1/devices/c",
    ]);
    expect(overlapped).toBe(false);
  });
});

describe("removeAllBindings", () => {
  it("deletes the data bindings then the order bindings, one after the other", async () => {
    const api = mockApi({
      "DELETE /api/v1/equipments/e/data-bindings/d1": { status: 204 },
      "DELETE /api/v1/equipments/e/data-bindings/d2": { status: 204 },
      "DELETE /api/v1/equipments/e/order-bindings/o1": { status: 204 },
    });
    await removeAllBindings("e", [{ id: "d1" }, { id: "d2" }], [{ id: "o1" }]);
    expect(api.calls.map((c) => c.key)).toEqual([
      "DELETE /api/v1/equipments/e/data-bindings/d1",
      "DELETE /api/v1/equipments/e/data-bindings/d2",
      "DELETE /api/v1/equipments/e/order-bindings/o1",
    ]);
  });

  it("stops at the first refusal and throws, the third request not sent", async () => {
    const api = mockApi({
      "DELETE /api/v1/equipments/e/data-bindings/d1": { status: 204 },
      "DELETE /api/v1/equipments/e/data-bindings/d2": {
        status: 404,
        body: { error: "Binding not found" },
      },
      "DELETE /api/v1/equipments/e/order-bindings/o1": { status: 204 },
    });
    await expect(
      removeAllBindings("e", [{ id: "d1" }, { id: "d2" }], [{ id: "o1" }]),
    ).rejects.toThrow(ApiError);
    expect(api.calls).toHaveLength(2);
  });
});

describe("the binding rules of the water heater, the heater and the water valve (spec 084)", () => {
  const dataOf = (type: string, cats: string[]) => cats.filter((c) => isRelevantData(c, type));
  const ordersOf = (type: string, keys: string[]) => keys.filter((k) => isRelevantOrder(k, type));

  it("lists the data and orders of Sowel's rules, exactly", () => {
    const all = [
      "on_off_state",
      "temperature",
      "power",
      "energy",
      "battery",
      "generic",
      "humidity",
    ];
    expect(dataOf("water_heater", all)).toEqual(["on_off_state", "temperature", "power", "energy"]);
    expect(dataOf("heater", all)).toEqual(["on_off_state", "power", "energy", "generic"]);
    expect(dataOf("water_valve", all)).toEqual([
      "on_off_state",
      "power",
      "energy",
      "battery",
      "generic",
    ]);
    expect(ordersOf("water_heater", ["state", "brightness"])).toEqual(["state"]);
    expect(ordersOf("heater", ["state", "brightness"])).toEqual(["state"]);
    const valve = [
      "state",
      "irrigation_duration",
      "irrigation_interval",
      "irrigation_capacity",
      "total_number",
      "auto_close_when_water_shortage",
    ];
    expect(ordersOf("water_valve", [...valve, "R1", "color"])).toEqual(valve);
  });

  it("does not offer a valve a temperature", () => {
    expect(isRelevantData("temperature", "water_valve")).toBe(false);
  });

  it("binds a metered relay to a water heater as state, power, energy and water_temperature", () => {
    const relay = deviceWithData(
      "m",
      "Metered relay",
      [
        ["state", "on_off_state", "enum"],
        ["power", "power"],
        ["energy", "energy"],
        ["temperature", "temperature"],
        ["voltage", "voltage"],
      ],
      {},
      [{ key: "state", type: "enum", category: "toggle_power", enumValues: ["ON", "OFF"] }],
    );
    expect(summary(computeBindingPlan([relay], "water_heater"))).toEqual([
      "data:state>state",
      "data:power>power",
      "data:energy>energy",
      "data:temperature>water_temperature",
      "order:state>state",
    ]);
  });

  it("gives a heater's on_off_state data the alias state", () => {
    const relay = deviceWithData("r", "Relay", [["power1", "on_off_state", "boolean"]]);
    expect(summary(computeBindingPlan([relay], "heater"))).toEqual(["data:power1>state"]);
  });

  it("aliases the six water valve keys and the on/off order", () => {
    const valve = deviceWithData(
      "v",
      "Valve",
      [
        ["current_device_status", "generic", "text"],
        ["battery", "battery"],
      ],
      {},
      [
        { key: "state", type: "enum", category: "toggle_power", enumValues: ["ON", "OFF"] },
        { key: "irrigation_duration", type: "number" },
        { key: "irrigation_interval", type: "number" },
        { key: "irrigation_capacity", type: "number" },
        { key: "total_number", type: "number" },
        { key: "auto_close_when_water_shortage", type: "boolean" },
      ],
    );
    expect(summary(computeBindingPlan([valve], "water_valve"))).toEqual([
      "data:current_device_status>status",
      "data:battery>battery",
      "order:state>state",
      "order:irrigation_duration>duration",
      "order:irrigation_interval>interval",
      "order:irrigation_capacity>capacity",
      "order:total_number>cycles",
      "order:auto_close_when_water_shortage>autoCloseOnShortage",
    ]);
  });
});

describe("the energy meters and the appliance (spec 091)", () => {
  const plug = () =>
    deviceWithData(
      "p",
      "Plug",
      [
        ["state", "on_off_state", "boolean"],
        ["power", "power"],
        ["energy", "energy"],
        ["humidity", "humidity"],
      ],
      {},
      [{ key: "state", type: "boolean", category: "toggle_power" }],
    );

  it.each(["energy_meter", "main_energy_meter", "energy_production_meter"])(
    "binds power and energy only, and no order, for %s",
    (type) => {
      expect(summary(computeBindingPlan([plug()], type))).toEqual([
        "data:power>power",
        "data:energy>energy",
      ]);
    },
  );

  it("binds an appliance's generic, power and energy data, and no order", () => {
    const device = deviceWithData("a", "Washer", [
      ["status", "generic", "text"],
      ["power", "power"],
      ["energy", "energy"],
    ]);
    expect(summary(computeBindingPlan([device], "appliance"))).toEqual([
      "data:status>status",
      "data:power>power",
      "data:energy>energy",
    ]);
    expect(isRelevantOrder("state", "appliance")).toBe(false);
  });
});

describe("the awning, door, gate, pool pump and pool cover (spec 091)", () => {
  it("binds a gate's relay order under command and its contact under its key", () => {
    const device = fixtures.zbminir2();
    device.data = [
      ...device.data,
      {
        id: "zb-contact",
        deviceId: "zb",
        key: "contact",
        type: "boolean",
        category: "contact_door",
        value: true,
        lastUpdated: null,
      },
    ];
    expect(summary(computeBindingPlan([device], "gate"))).toEqual([
      "data:contact>contact",
      "order:state>command",
    ]);
  });

  it("aliases a gate's R1 and gate_trigger as command", () => {
    const board = deviceWithData("g", "Board", [], {}, [{ key: "R1", type: "boolean" }]);
    expect(summary(computeBindingPlan([board], "gate"))).toEqual(["order:R1>command"]);
    const rts = deviceWithData("s", "RTS", [], {}, [
      { key: "gate_trigger", type: "boolean", category: "gate_trigger" },
    ]);
    expect(summary(computeBindingPlan([rts], "gate"))).toEqual(["order:gate_trigger>command"]);
  });

  it("binds a door's end-state word under state, whatever the device calls it", () => {
    const device = deviceWithData(
      "d",
      "Door",
      [
        ["position", "shutter_position"],
        ["door", "generic", "enum"],
      ],
      {},
      [
        {
          key: "state",
          type: "enum",
          category: "shutter_move",
          enumValues: ["OPEN", "CLOSE", "STOP"],
        },
      ],
    );
    device.data[1].enumValues = ["OPEN", "CLOSED", "FAULT"];
    expect(summary(computeBindingPlan([device], "door"))).toEqual([
      "data:position>position",
      "data:door>state",
      "order:state>state",
    ]);
  });

  it("binds a pool cover's orders under state and position", () => {
    const device = deviceWithData("m", "Cover", [["pos", "shutter_position"]], {}, [
      { key: "move", type: "enum", category: "shutter_move" },
      { key: "go", type: "number", category: "set_shutter_position" },
    ]);
    expect(summary(computeBindingPlan([device], "pool_cover"))).toEqual([
      "data:pos>position",
      "order:move>state",
      "order:go>position",
    ]);
  });

  it("keeps a key no contract knows as the alias of a pool pump", () => {
    const board = deviceWithData("p", "Board", [], {}, [
      { key: "R1", type: "enum", enumValues: ["ON", "OFF"] },
    ]);
    expect(summary(computeBindingPlan([board], "pool_pump"))).toEqual(["order:R1>R1"]);
  });

  it("lists the rules of the five types", () => {
    expect(isRelevantData("contact_door", "gate")).toBe(true);
    expect(isRelevantData("on_off_state", "gate")).toBe(false);
    expect(isRelevantData("shutter_position", "awning")).toBe(true);
    expect(isRelevantData("generic", "door")).toBe(true);
    expect(isRelevantData("on_off_state", "pool_pump")).toBe(true);
    expect(isRelevantOrder("gate_trigger", "gate")).toBe(true);
    expect(isRelevantOrder("state", "gate")).toBe(false);
  });
});

describe("the virtual binding of a gate or a pool cover (spec 091)", () => {
  it("is left out of the bindings a device holds, so a change of devices never removes it", () => {
    const virtual = dataBinding("state", "opening_state", "open", {
      id: "virtual:gate_state:g",
      deviceDataId: "",
      deviceId: "",
    });
    const real = dataBinding("contact", "contact_door", true);
    expect(deviceDataBindings([virtual, real])).toEqual([real]);
  });
});

describe("a ventilation's roles (spec 094, Sowel's vmcAlias)", () => {
  const relay = (id: string, keys: string[]) =>
    deviceWithData(
      id,
      "Relay",
      keys.map((k) => [k, "on_off_state", "boolean"] as [string, "on_off_state", "boolean"]),
      {},
      keys.map((key) => ({ key, type: "boolean" as const, category: "toggle_power" as const })),
    );

  it("aliases two plain relays low then low_2: the second is renamed by hand", () => {
    expect(
      summary(computeBindingPlan([relay("a", ["state"]), relay("b", ["state"])], "vmc")),
    ).toEqual(["data:state>low", "data:state>low_2", "order:state>low", "order:state>low_2"]);
  });

  it("a second device added when low is bound gets low_2 again", () => {
    const first = relay("a", ["state"]);
    const bound = computeBindingPlan([first], "vmc");
    expect(summary(bound)).toEqual(["data:state>low", "order:state>low"]);
    const more = computeMissingBindings(
      [first, relay("b", ["state"])],
      "vmc",
      [dataBinding("low", "on_off_state", false, { deviceDataId: "a-state" })],
      [orderBindingOf("e", "low", "boolean", { deviceOrderId: "a-o-state" })],
    );
    expect(summary(more)).toEqual(["data:state>low_2", "order:state>low_2"]);
  });

  it("a two-output relay is low and high at once, the data aliased the same, keys sorted without case", () => {
    const plan = computeBindingPlan([relay("a", ["State_L2", "state_l1"])], "vmc");
    expect(summary(plan).sort()).toEqual(
      [
        "data:State_L2>high",
        "data:state_l1>low",
        "order:State_L2>high",
        "order:state_l1>low",
      ].sort(),
    );
  });

  it("a third on/off order is not bound: only the first two keys make the candidate", () => {
    const plan = computeBindingPlan([relay("a", ["l1", "l2", "l3"])], "vmc");
    expect(summary(plan).filter((b) => b.includes("l3"))).toEqual([]);
  });
});

// Spec 093: a two-output relay (a Sonoff MINI DUO) and the channel picked in the form.
const duo = () =>
  deviceWithData(
    "duo",
    "MINI DUO",
    [
      ["state_l1", "on_off_state", "boolean"],
      ["state_l2", "on_off_state", "boolean"],
    ],
    {},
    [
      { key: "state_l1", category: "toggle_power" },
      { key: "state_l2", category: "toggle_power" },
    ],
  );

describe("computeBindingPlan with a picked channel (spec 093)", () => {
  it("binds the picked output's data and order under state, and nothing else", () => {
    const plan = computeBindingPlan([duo()], "light_onoff", { duo: "state_l2" });
    expect(summary(plan)).toEqual(["data:state_l2>state", "order:state_l2>state"]);
    expect(plan[0].sourceId).toBe("duo-state_l2");
    expect(plan[1].sourceId).toBe("duo-o-state_l2");
  });

  it("binds the first candidate, state_l1, when no channel was picked", () => {
    expect(summary(computeBindingPlan([duo()], "light_onoff"))).toEqual([
      "data:state_l1>state",
      "order:state_l1>state",
    ]);
    expect(summary(computeBindingPlan([duo()], "light_onoff", {}))).toEqual([
      "data:state_l1>state",
      "order:state_l1>state",
    ]);
  });

  it("falls back to the first candidate for a pick that is not one of the device's", () => {
    expect(summary(computeBindingPlan([duo()], "light_onoff", { duo: "nope" }))).toEqual([
      "data:state_l1>state",
      "order:state_l1>state",
    ]);
  });

  it("counts the picked channel's bindings", () => {
    expect(countPlanned([duo()], "light_onoff", { duo: "state_l2" })).toEqual({
      data: 1,
      orders: 1,
    });
  });
});

describe("one output of a multi-output relay (issue 234)", () => {
  const TYPES = ["heater", "water_heater", "water_valve"] as const;
  const onOff = (key: string) => ({ key, category: "toggle_power" as const });
  const single = () =>
    deviceWithData("one", "Relay", [["state", "on_off_state", "boolean"]], {}, [onOff("state")]);
  const duo = () =>
    deviceWithData(
      "duo",
      "MINI DUO",
      [
        ["state_l1", "on_off_state", "boolean"],
        ["state_l2", "on_off_state", "boolean"],
      ],
      {},
      [onOff("state_l1"), onOff("state_l2")],
    );

  it("binds a one-output relay as before", () => {
    for (const type of TYPES) {
      expect(summary(computeBindingPlan([single()], type))).toEqual([
        "data:state>state",
        "order:state>state",
      ]);
    }
  });

  it("binds only the chosen output, its order and the state of the same key", () => {
    for (const type of TYPES) {
      expect(summary(computeBindingPlan([duo()], type, { duo: "state_l2" }))).toEqual([
        "data:state_l2>state",
        "order:state_l2>state",
      ]);
      expect(summary(computeBindingPlan([duo()], type))).toEqual([
        "data:state_l1>state",
        "order:state_l1>state",
      ]);
      expect(countPlanned([duo()], type, { duo: "state_l2" })).toEqual({ data: 1, orders: 1 });
    }
  });

  it("keeps a heater's other readings", () => {
    const device = duo();
    device.data.push(...deviceWithData("duo", "MINI DUO", [["total", "generic"]]).data);
    expect(summary(computeBindingPlan([device], "heater", { duo: "state_l2" }))).toEqual([
      "data:state_l2>state",
      "data:total>total",
      "order:state_l2>state",
    ]);
  });

  it("keeps a valve's other readings and irrigation orders, none for a water heater", () => {
    const device = duo();
    const extra = deviceWithData(
      "duo",
      "MINI DUO",
      [
        ["power", "power"],
        ["temperature", "temperature"],
        ["battery", "battery"],
      ],
      {},
      [{ key: "irrigation_duration", type: "number" }],
    );
    device.data.push(...extra.data);
    device.orders.push(...extra.orders);
    expect(summary(computeBindingPlan([device], "water_heater", { duo: "state_l2" }))).toEqual([
      "data:state_l2>state",
      "order:state_l2>state",
    ]);
    expect(summary(computeBindingPlan([device], "water_valve", { duo: "state_l2" }))).toEqual([
      "data:state_l2>state",
      "data:battery>battery",
      "order:state_l2>state",
      "order:irrigation_duration>duration",
    ]);
  });

  it("offers the missing bindings of the output already bound, not of the other one", () => {
    for (const type of ["switch", ...TYPES]) {
      expect(
        summary(
          computeMissingBindings([duo()], type, [], [orderBinding("duo-o-state_l2", "state")]),
        ),
      ).toEqual(["data:state_l2>state"]);
    }
  });

  it("offers no output's binding when the states of both are bound and no order", () => {
    const bound = [
      dataBinding("state", "on_off_state", true, { deviceDataId: "duo-state_l1" }),
      dataBinding("state_2", "on_off_state", true, { deviceDataId: "duo-state_l2" }),
    ];
    for (const type of TYPES) {
      expect(computeMissingBindings([duo()], type, bound, [])).toEqual([]);
    }
  });
});

// Spec 127 R3: the readings a new equipment gains from its contract.
describe("the readings of the whole device", () => {
  const relay = (outputs: string[], extra: [string, DataCategory][]) =>
    deviceWithData(
      "m",
      "Relay",
      [
        ...outputs.map((k): [string, DataCategory, DataType] => [k, "on_off_state", "boolean"]),
        ...extra,
      ],
      {},
      outputs.map((key) => ({ key, type: "boolean", category: "toggle_power" })),
    );
  const metering: [string, DataCategory][] = [
    ["power", "power"],
    ["energy", "energy"],
    ["voltage", "voltage"],
  ];
  const types = ["light_onoff", "light_dimmable", "light_color", "switch", "pool_pump"];
  const outputTypes = ["heater", "water_valve"];

  it("gives a metered relay's power and energy, never its voltage", () => {
    for (const type of [...types, "water_valve"]) {
      expect(summary(computeBindingPlan([relay(["state"], metering)], type)), type).toEqual([
        "data:state>state",
        "data:power>power",
        "data:energy>energy",
        "order:state>state",
      ]);
    }
  });

  it("gives a heater what a meter reads, not what its own relay does", () => {
    const heater = (outputs: string[]) =>
      summary(computeBindingPlan([relay(outputs, metering)], "heater"));
    expect(heater(["state"])).toEqual(["data:state>state", "order:state>state"]);
    expect(heater([])).toEqual(["data:power>power", "data:energy>energy"]);
  });

  it("gives the power of a relay with two outputs to no single output", () => {
    for (const type of [...types, ...outputTypes, "water_heater"]) {
      const plan = summary(
        computeBindingPlan([relay(["state_l1", "state_l2"], metering)], type, { m: "state_l2" }),
      );
      expect(plan, type).toEqual(["data:state_l2>state", "order:state_l2>state"]);
    }
  });

  it("gives a ventilation on both outputs the power of the relay", () => {
    expect(summary(computeBindingPlan([relay(["state_l1", "state_l2"], metering)], "vmc"))).toEqual(
      [
        "data:state_l1>low",
        "data:state_l2>high",
        "data:power>power",
        "data:energy>energy",
        "order:state_l1>low",
        "order:state_l2>high",
      ],
    );
  });

  it("leaves to the meter of a relay what the meter reads, but on a plug", () => {
    const device = relay(["state"], metering);
    const id = (key: string) => device.data.find((d) => d.key === key)!.id;
    const meter = { id: "meter", dataBindings: [{ deviceDataId: id("energy") }] };
    const plan = (type: string, exceptId?: string) =>
      summary(computeBindingPlan([device], type, {}, readingsOfOthers([meter], exceptId)));
    // Its power too: the same consumption, under another reading.
    expect(plan("light_onoff")).toEqual(["data:state>state", "order:state>state"]);
    // Its own bindings are not another equipment's; a plug and a meter are there to measure.
    expect(plan("light_onoff", "meter")).toContain("data:energy>energy");
    for (const type of ["switch", "energy_meter"]) {
      expect(plan(type), type).toContain("data:energy>energy");
    }
    // The page of the light does not offer it for ever as a missing binding.
    const bound = [dataBinding("state", "on_off_state", true, { deviceDataId: id("state") })];
    const missing = (others?: ReadonlySet<string>) =>
      computeMissingBindings([device], "light_onoff", bound, [], others).map((b) => b.key);
    expect(missing()).toEqual(["power", "energy", "state"]);
    expect(missing(readingsOfOthers([meter]))).toEqual(["state"]);
  });

  it("does not take the motor's order for a heater's", () => {
    const module = deviceWithData("s", "Shutter", [["state", "generic", "text"]], {}, [
      { key: "state", category: "shutter_move", type: "enum" },
    ]);
    expect(summary(computeBindingPlan([module], "heater"))).toEqual(["data:state>state"]);
  });

  it("gives a shutter its battery, and a device without a command nothing", () => {
    const data: [string, DataCategory][] = [
      ["position", "shutter_position"],
      ["battery", "battery"],
    ];
    const shutter = deviceWithData("s", "Shutter", data, {}, [
      { key: "position", category: "set_shutter_position", type: "number" },
    ]);
    expect(summary(computeBindingPlan([shutter], "shutter"))).toEqual([
      "data:position>position",
      "data:battery>battery",
      "order:position>position",
    ]);
    const sensor = deviceWithData("s", "Sensor", data, {}, []);
    expect(computeBindingPlan([sensor], "shutter")).toEqual([]);
  });
});
