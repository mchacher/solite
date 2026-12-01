import { describe, expect, it } from "vitest";
import type { TFunction } from "i18next";
import { en } from "../../i18n/messages";
import { awning, door, gate, poolCover } from "../dashboard/tile-fixtures";
import { hasRowStateIcon, rowStateOf } from "./row-state-icon";

const t = ((key: string, options?: { value?: string }) =>
  (en[key] ?? key).replace("{{value}}", options?.value ?? "")) as unknown as TFunction;

describe("the state a row draws in its icon (spec 091)", () => {
  it("serves the awning, the pool cover, the door and the gate", () => {
    for (const eq of [awning(), poolCover(), door(), gate()])
      expect(hasRowStateIcon(eq)).toBe(true);
  });

  it("says the awning's position in its own words", () => {
    expect(rowStateOf(awning("a", "A", "z", 0), t)?.label).toBe("Retracted");
    expect(rowStateOf(awning("a", "A", "z", 100), t)?.label).toBe("Deployed");
    expect(rowStateOf(awning("a", "A", "z", null), t)).toBeNull();
  });

  it("says the door's word, moving and fault keep their pill, else its position", () => {
    expect(rowStateOf(door("d", "D", "z", { word: "OPEN" }), t)?.label).toBe("Open");
    expect(rowStateOf(door("d", "D", "z", { word: "FAULT" }), t)).toMatchObject({
      label: "Fault",
      keepPill: true,
    });
    expect(rowStateOf(door("d", "D", "z", { word: "OPENING" }), t)?.keepPill).toBe(true);
    expect(rowStateOf(door("d", "D", "z", { position: 0 }), t)?.label).toBe("Closed");
    expect(rowStateOf(door("d", "D", "z", {}), t)).toBeNull();
  });

  it("says the gate's state, and keeps the pill when it is unknown", () => {
    expect(rowStateOf(gate("g", "G", "z", "open"), t)?.label).toBe("Open");
    expect(rowStateOf(gate("g", "G", "z", "unknown"), t)).toMatchObject({
      icon: null,
      keepPill: true,
    });
  });

  it("says the pool cover's position as a shutter", () => {
    expect(rowStateOf(poolCover("c", "C", "z", 0), t)?.label).toBe("Closed");
    expect(rowStateOf(poolCover("c", "C", "z", 100), t)?.label).toBe("Open");
  });
});
