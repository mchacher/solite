import { describe, expect, it } from "vitest";
import { fixtures } from "../../test-utils";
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
