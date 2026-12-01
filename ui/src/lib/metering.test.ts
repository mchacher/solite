import { describe, it, expect } from "vitest";
import { dataBinding, equipment } from "../test-utils";
import type { EquipmentWithDetails } from "../types";
import { isSubmeterEquipment } from "./metering";

function eq(type: EquipmentWithDetails["type"], bindings: ReturnType<typeof dataBinding>[]) {
  return { ...equipment("e", "E", type, "z"), dataBindings: bindings };
}

describe("isSubmeterEquipment (Sowel's cases, spec 096)", () => {
  it("an energy_meter without bindings is a submeter, on its type alone", () => {
    expect(isSubmeterEquipment(eq("energy_meter", []))).toBe(true);
  });

  it("a switch with a numeric power is a submeter", () => {
    expect(isSubmeterEquipment(eq("switch", [dataBinding("power", "power", 12)]))).toBe(true);
  });

  it("a main_energy_meter is not, whatever it is bound to", () => {
    expect(isSubmeterEquipment(eq("main_energy_meter", [dataBinding("power", "power", 12)]))).toBe(
      false,
    );
  });

  it("a boolean power is a state, not a measure", () => {
    expect(isSubmeterEquipment(eq("switch", [dataBinding("power", "power", true)]))).toBe(false);
  });
});
