// `isSensor` as Sowel's useEquipmentState: a button is read like a sensor (its readings show).
import { describe, expect, it } from "vitest";
import { equipment } from "../../test-utils";
import { useEquipmentState } from "./useEquipmentState";

describe("useEquipmentState isSensor", () => {
  it.each([
    ["sensor", true],
    ["button", true],
    ["light_onoff", false],
    ["shutter", false],
    ["thermostat", false],
    ["switch", false],
  ] as const)("%s -> %s", (type, expected) => {
    expect(useEquipmentState(equipment("e", "E", type, "z")).isSensor).toBe(expected);
  });
});
