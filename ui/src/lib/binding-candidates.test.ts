import { describe, expect, it } from "vitest";
import { deviceWithData, fixtures } from "../test-utils";
import {
  computeBindingCandidates,
  isOnOffOrder,
  isThermostatDevice,
  type CandidateData,
  type CandidateOrder,
} from "./binding-candidates";

const of = (d: ReturnType<typeof fixtures.zbminir2>) =>
  [d.data as CandidateData[], d.orders as CandidateOrder[]] as const;

describe("computeBindingCandidates", () => {
  it.each(["light_onoff", "switch"] as const)("gives the ZBMINIR2 one candidate for %s", (type) => {
    const [data, orders] = of(fixtures.zbminir2());
    expect(computeBindingCandidates(type, data, orders)).toEqual([
      { id: "state", label: "state", dataKeys: ["state"], orderKeys: ["state"] },
    ]);
  });

  it("gives a dimmable bulb its brightness for light_dimmable", () => {
    const [data, orders] = of(fixtures.bulb());
    const [candidate] = computeBindingCandidates("light_dimmable", data, orders);
    expect(candidate.orderKeys).toEqual(["state", "brightness"]);
    expect(candidate.dataKeys).toEqual(["state", "brightness"]);
  });

  it("gives a colour bulb one candidate for light_color, with its colour temperature", () => {
    const [data, orders] = of(fixtures.colorBulb());
    const candidates = computeBindingCandidates("light_color", data, orders);
    expect(candidates).toEqual([
      {
        id: "state",
        label: "state",
        dataKeys: ["state", "brightness", "color_temp"],
        orderKeys: ["state", "brightness", "color_temp"],
      },
    ]);
  });

  it("gives the ZBMINIR2 one on/off candidate for light_dimmable, as Sowel", () => {
    const [data, orders] = of(fixtures.zbminir2());
    const candidates = computeBindingCandidates("light_dimmable", data, orders);
    expect(candidates).toHaveLength(1);
    expect(candidates[0].orderKeys).toEqual(["state"]);
  });

  it("gives the TH01 no candidate for a light", () => {
    const [data, orders] = of(fixtures.th01());
    expect(computeBindingCandidates("light_onoff", data, orders)).toEqual([]);
  });

  it("takes an enum order of ON and OFF with no category as an on/off order", () => {
    expect(isOnOffOrder({ key: "power1", type: "enum", enumValues: ["ON", "OFF"] })).toBe(true);
    expect(isOnOffOrder({ key: "x", type: "enum", enumValues: ["ON", "AUTO"] })).toBe(false);
  });

  it("does not take a boolean order of another category as an on/off order", () => {
    expect(isOnOffOrder({ key: "eco", type: "boolean", category: "set_setpoint" })).toBe(false);
    expect(isOnOffOrder({ key: "eco", type: "boolean" })).toBe(false);
  });

  it("groups a shutter's orders and data by category", () => {
    const d = deviceWithData("s", "Shutter", [["position", "shutter_position"]], {}, [
      { key: "position", category: "set_shutter_position", type: "number" },
      { key: "move", category: "shutter_move", type: "enum" },
    ]);
    expect(
      computeBindingCandidates("shutter", d.data as CandidateData[], d.orders as CandidateOrder[]),
    ).toEqual([
      { id: "shutter1", label: "Shutter", dataKeys: ["position"], orderKeys: ["position", "move"] },
    ]);
  });

  it("gives nothing for a type that is not candidate-based", () => {
    const [data, orders] = of(fixtures.th01());
    expect(computeBindingCandidates("sensor", data, orders)).toEqual([]);
  });
});

describe("isThermostatDevice", () => {
  it("is true for a setpoint data, true for a set_setpoint order, false for neither", () => {
    expect(isThermostatDevice([{ category: "setpoint" }], [])).toBe(true);
    expect(isThermostatDevice([], [{ category: "set_setpoint" }])).toBe(true);
    expect(isThermostatDevice([{ category: "temperature" }], [{ category: "toggle_power" }])).toBe(
      false,
    );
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
      ],
      {},
      [{ key: "state", type: "boolean", category: "toggle_power" }],
    );

  it.each(["energy_meter", "main_energy_meter", "energy_production_meter", "appliance"] as const)(
    'gives a metering plug one "all" candidate for %s',
    (type) => {
      const [data, orders] = of(plug());
      expect(computeBindingCandidates(type, data, orders)).toEqual([
        {
          id: "all",
          label: "All data/orders",
          dataKeys: ["state", "power", "energy"],
          orderKeys: ["state"],
        },
      ]);
    },
  );

  it("gives a device with nothing no candidate", () => {
    expect(computeBindingCandidates("energy_meter", [], [])).toEqual([]);
  });
});

describe("the awning, the door, the pool cover, the pool pump and the gate (spec 091)", () => {
  const mover = () =>
    deviceWithData("m", "Mover", [["position", "shutter_position"]], {}, [
      {
        key: "state",
        type: "enum",
        category: "shutter_move",
        enumValues: ["OPEN", "CLOSE", "STOP"],
      },
      { key: "position", type: "number", category: "set_shutter_position" },
    ]);
  const relay2 = () =>
    deviceWithData(
      "r",
      "Two relays",
      [
        ["l1", "on_off_state", "boolean"],
        ["l2", "on_off_state", "boolean"],
      ],
      {},
      [
        { key: "l1", type: "boolean", category: "toggle_power" },
        { key: "l2", type: "boolean", category: "toggle_power" },
      ],
    );

  it("gives a pool pump one candidate per on/off channel, with the data of the same key", () => {
    const [data, orders] = of(relay2());
    expect(computeBindingCandidates("pool_pump", data, orders)).toEqual([
      { id: "l1", label: "l1", dataKeys: ["l1"], orderKeys: ["l1"] },
      { id: "l2", label: "l2", dataKeys: ["l2"], orderKeys: ["l2"] },
    ]);
    const [plugData, plugOrders] = of(fixtures.zbminir2());
    expect(computeBindingCandidates("pool_pump", plugData, plugOrders)).toHaveLength(1);
  });

  it.each(["awning", "door", "pool_cover"] as const)(
    "gives %s one candidate with the shutter's orders and its position",
    (type) => {
      const [data, orders] = of(mover());
      expect(computeBindingCandidates(type, data, orders)).toEqual([
        {
          id: "shutter1",
          label: "Shutter",
          dataKeys: ["position"],
          orderKeys: ["state", "position"],
        },
      ]);
    },
  );

  const withWord = (values: string[] | null, extraChannel = false) => {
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
        ...(extraChannel
          ? [{ key: "shutter_move", type: "enum" as const, category: "shutter_move" as const }]
          : []),
      ],
    );
    if (values) device.data[1].enumValues = values;
    return device;
  };

  it("attaches a door's end-state word to its candidate", () => {
    const [data, orders] = of(withWord(["OPEN", "CLOSED", "FAULT"]));
    const [candidate] = computeBindingCandidates("door", data, orders);
    expect(candidate.dataKeys).toEqual(["position", "door"]);
  });

  it("does not attach a word an ON/OFF enum speaks, nor to an awning", () => {
    const [on, onOrders] = of(withWord(["ON", "OFF"]));
    expect(computeBindingCandidates("door", on, onOrders)[0].dataKeys).toEqual(["position"]);
    const [data, orders] = of(withWord(["OPEN", "CLOSED", "FAULT"]));
    expect(computeBindingCandidates("awning", data, orders)[0].dataKeys).toEqual(["position"]);
  });

  const gateRelay = () => {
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
    return device;
  };

  it("gives a gate on a relay the order and the contact, not the relay's own state", () => {
    const [data, orders] = of(gateRelay());
    expect(computeBindingCandidates("gate", data, orders)).toEqual([
      { id: "state", label: "state", dataKeys: ["contact"], orderKeys: ["state"] },
    ]);
  });

  it("gives a gate one candidate per trigger: R1 and R2", () => {
    const device = deviceWithData("g", "Board", [], {}, [
      { key: "R1", type: "boolean" },
      { key: "R2", type: "boolean" },
      { key: "turbo_mode", type: "boolean" },
    ]);
    const [data, orders] = of(device);
    expect(computeBindingCandidates("gate", data, orders).map((c) => c.id)).toEqual(["R1", "R2"]);
  });

  it("gives a contact-only device a contact candidate, a temperature sensor none", () => {
    const contact = deviceWithData("c", "Contact", [["contact", "contact_door", "boolean"]]);
    const [data, orders] = of(contact);
    expect(computeBindingCandidates("gate", data, orders)).toEqual([
      { id: "contact", label: "Contact sensor", dataKeys: ["contact"], orderKeys: [] },
    ]);
    const [tData, tOrders] = of(fixtures.th01());
    expect(computeBindingCandidates("gate", tData, tOrders)).toEqual([]);
  });
});

describe("the ventilation's candidate (spec 094, Sowel's spec 153)", () => {
  const relay = (id: string, keys: string[]) =>
    deviceWithData(
      id,
      "Relay",
      keys.map((k) => [k, "on_off_state", "boolean"] as [string, "on_off_state", "boolean"]),
      {},
      keys.map((key) => ({ key, type: "boolean" as const, category: "toggle_power" as const })),
    );
  const candidates = (keys: string[]) => {
    const d = relay("r", keys);
    return computeBindingCandidates("vmc", d.data as CandidateData[], d.orders as CandidateOrder[]);
  };

  it("gives a two-channel relay one candidate with both keys, a single relay one with one", () => {
    expect(candidates(["state_l1", "state_l2"])).toEqual([
      {
        id: "vmc",
        label: "Ventilation",
        dataKeys: ["state_l1", "state_l2"],
        orderKeys: ["state_l1", "state_l2"],
      },
    ]);
    expect(candidates(["state"])[0].orderKeys).toEqual(["state"]);
  });

  it("gives none to a device with no on/off order and the first two keys of three", () => {
    const sensor = fixtures.th01();
    expect(
      computeBindingCandidates(
        "vmc",
        sensor.data as CandidateData[],
        sensor.orders as CandidateOrder[],
      ),
    ).toEqual([]);
    expect(candidates(["c", "a", "b"])[0].orderKeys).toEqual(["a", "b"]);
  });
});
