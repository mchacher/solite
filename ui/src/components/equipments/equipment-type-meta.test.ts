import { describe, expect, it } from "vitest";
import { deviceWithData, fixtures } from "../../test-utils";
import { en, fr } from "../../i18n/messages";
import {
  isCompatible,
  SOLITE_EQUIPMENT_TYPES,
  TYPE_ICONS,
  TYPE_LABELS,
} from "./equipment-type-meta";
import type { EquipmentType } from "../../types";

const TYPES: EquipmentType[] = [
  "light_onoff",
  "light_dimmable",
  "shutter",
  "sensor",
  "switch",
  "thermostat",
  "button",
];
const fits = (device: Parameters<typeof isCompatible>[1]) =>
  TYPES.filter((type) => isCompatible(type, device));

describe("isCompatible", () => {
  it("fits the ZBMINIR2 to light_onoff, switch and light_dimmable", () => {
    expect(fits(fixtures.zbminir2())).toEqual(["light_onoff", "light_dimmable", "switch"]);
  });
  it("fits the TH01 and the MS01 to sensor only", () => {
    expect(fits(fixtures.th01())).toEqual(["sensor"]);
    expect(fits(fixtures.ms01())).toEqual(["sensor"]);
  });
  it("fits a bulb to the three light types", () => {
    expect(fits(fixtures.bulb())).toEqual(["light_onoff", "light_dimmable", "switch"]);
  });
  it("fits a device with only voltage to nothing", () => {
    expect(fits(fixtures.voltageOnly())).toEqual([]);
  });
});

describe("the three types of spec 084", () => {
  it("are offered by the form, with their English and French labels and an icon", () => {
    for (const type of ["water_heater", "heater", "water_valve"] as const) {
      expect(SOLITE_EQUIPMENT_TYPES).toContain(type);
      expect(TYPE_ICONS[type]).toBeTruthy();
      expect(en[TYPE_LABELS[type]!], type).toBeTruthy();
      expect(fr[TYPE_LABELS[type]!], type).toBeTruthy();
    }
    expect(en["equipments.type.water_heater"]).toBe("Water Heater");
    expect(fr["equipments.type.water_heater"]).toBe("Chauffe-eau");
    expect(fr["equipments.type.heater"]).toBe("Radiateur électrique");
    expect(fr["equipments.type.water_valve"]).toBe("Vanne d'arrosage");
  });

  it("fit a relay by its on/off state, and not a sensor", () => {
    for (const type of ["water_heater", "heater", "water_valve"] as const) {
      expect(isCompatible(type, fixtures.zbminir2()), type).toBe(true);
      expect(isCompatible(type, fixtures.th01()), type).toBe(false);
    }
  });
});

describe("the four types of spec 091 (block A)", () => {
  const TYPES_A = [
    "energy_meter",
    "main_energy_meter",
    "energy_production_meter",
    "appliance",
  ] as const;

  it("are offered with an icon and an English and a French label", () => {
    for (const type of TYPES_A) {
      expect(SOLITE_EQUIPMENT_TYPES).toContain(type);
      expect(TYPE_ICONS[type]).toBeTruthy();
      expect(en[TYPE_LABELS[type]!], type).toBeTruthy();
      expect(fr[TYPE_LABELS[type]!], type).toBeTruthy();
    }
    expect(en["equipments.type.main_energy_meter"]).toBe("Energy Meter (main)");
    expect(fr["equipments.type.appliance"]).toBe("Électroménager");
  });

  it("leaves the other types to Sowel: weather is not offered", () => {
    expect(SOLITE_EQUIPMENT_TYPES).not.toContain("weather");
    expect(SOLITE_EQUIPMENT_TYPES).toHaveLength(21);
  });

  it("fits a device with an energy or a power data to a meter, any device to an appliance", () => {
    const plug = deviceWithData("p", "Plug", [
      ["state", "on_off_state", "boolean"],
      ["power", "power"],
      ["energy", "energy"],
    ]);
    expect(isCompatible("energy_meter", plug)).toBe(true);
    expect(isCompatible("main_energy_meter", plug)).toBe(true);
    expect(isCompatible("energy_meter", fixtures.th01())).toBe(false);
    expect(isCompatible("appliance", plug)).toBe(true);
  });
});

describe("the five types of spec 091 (blocks B and D)", () => {
  const TYPES = ["awning", "door", "gate", "pool_pump", "pool_cover"] as const;

  it("are offered with an icon and an English and a French label, twenty-one in all", () => {
    for (const type of TYPES) {
      expect(SOLITE_EQUIPMENT_TYPES).toContain(type);
      expect(TYPE_ICONS[type]).toBeTruthy();
      expect(en[TYPE_LABELS[type]!], type).toBeTruthy();
      expect(fr[TYPE_LABELS[type]!], type).toBeTruthy();
    }
    expect(SOLITE_EQUIPMENT_TYPES).toHaveLength(21);
    expect(en["equipments.type.pool_cover"]).toBe("Pool cover");
    expect(fr["equipments.type.gate"]).toBe("Portail");
  });

  it("fits a shutter device to an awning, a door and a pool cover, a relay to a pool pump and a gate", () => {
    const shutter = deviceWithData("s", "Shutter", [["position", "shutter_position"]], {}, [
      { key: "state", type: "enum", category: "shutter_move" },
    ]);
    for (const type of ["awning", "door", "pool_cover"] as const) {
      expect(isCompatible(type, shutter), type).toBe(true);
      expect(isCompatible(type, fixtures.th01()), type).toBe(false);
    }
    for (const type of ["pool_pump", "gate"] as const) {
      expect(isCompatible(type, fixtures.zbminir2()), type).toBe(true);
      expect(isCompatible(type, fixtures.th01()), type).toBe(false);
    }
  });
});

describe("the ventilation (spec 094)", () => {
  it("is offered with the fan icon and Sowel's labels, and a two-channel relay fits it", () => {
    expect(SOLITE_EQUIPMENT_TYPES).toContain("vmc");
    expect(TYPE_ICONS.vmc).toBeTruthy();
    expect(en[TYPE_LABELS.vmc!]).toBe("Ventilation (VMC)");
    expect(fr[TYPE_LABELS.vmc!]).toBe("Ventilation (VMC)");
    for (const key of ["speed", "on", "off", "v1", "v2"]) {
      expect(en[`equipments.vmc.${key}`], key).toBeTruthy();
      expect(fr[`equipments.vmc.${key}`], key).toBeTruthy();
    }
    const relay = deviceWithData("r", "Relay", [["state_l1", "on_off_state", "boolean"]], {}, [
      { key: "state_l1", type: "boolean", category: "toggle_power" },
    ]);
    expect(isCompatible("vmc", relay)).toBe(true);
    expect(isCompatible("vmc", fixtures.th01())).toBe(false);
  });
});
