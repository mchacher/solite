import { describe, expect, it } from "vitest";
import { heater, waterHeater, waterValve } from "../dashboard/tile-fixtures";
import { isRunning } from "./equipment-running";

describe("isRunning, the types of spec 084", () => {
  it("takes the tile's colour for a water heater and a water valve whose relay is on", () => {
    expect(isRunning(waterHeater("w", "Boiler", "z", true))).toBe(true);
    expect(isRunning(waterHeater("w", "Boiler", "z", false))).toBe(false);
    expect(isRunning(waterValve("v", "Valve", "z", true))).toBe(true);
    expect(isRunning(waterValve("v", "Valve", "z", false))).toBe(false);
  });

  it("runs a heater in comfort (relay off), not in eco, not with no reading", () => {
    expect(isRunning(heater("h", "Radiator", "z", false))).toBe(true);
    expect(isRunning(heater("h", "Radiator", "z", true))).toBe(false);
    expect(isRunning(heater("h", "Radiator", "z", null))).toBe(false);
  });
});
