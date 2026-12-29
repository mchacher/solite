import { describe, expect, it } from "vitest";
import { gate } from "./tile-fixtures";
import { gateActionOf, gateCommandOf, gateStateOf } from "./gate-state";

describe("the gate's state and press (spec 091)", () => {
  it("reads the virtual binding by its category, whatever the alias", () => {
    expect(gateStateOf(gate("g", "Gate", "z", "open"))).toBe("open");
    expect(gateStateOf(gate("g", "Gate", "z", "closed"))).toBe("closed");
    expect(gateStateOf(gate("g", "Gate", "z", "unknown"))).toBe("unknown");
    expect(gateStateOf(gate("g", "Gate", "z", null))).toBe("unknown");
    expect(gateStateOf({ ...gate(), dataBindings: [] })).toBe("unknown");
  });

  it("reads the same state under gate_state, which a box of before sends, whatever the case (spec 128)", () => {
    const former = (value: string | null) => {
      const item = gate("g", "Gate", "z", value);
      return {
        ...item,
        dataBindings: item.dataBindings.map((d) =>
          d.category === "opening_state" ? { ...d, category: "gate_state" as const } : d,
        ),
      };
    };
    expect(gateStateOf(former("open"))).toBe("open");
    expect(gateStateOf(former("CLOSED"))).toBe("closed");
    expect(gateStateOf(former("unknown"))).toBe("unknown");
    expect(gateStateOf(former(null))).toBe("unknown");
  });

  it("names what a press does: close an open gate, open a closed one, else operate", () => {
    expect(gateActionOf("open")).toBe("close");
    expect(gateActionOf("closed")).toBe("open");
    expect(gateActionOf("unknown")).toBe("operate");
  });

  it("offers a command only for a boolean order and an enabled gate", () => {
    expect(gateCommandOf(gate())?.alias).toBe("command");
    expect(gateCommandOf(gate("g", "Gate", "z", "open", { enabled: false }))).toBeUndefined();
    expect(gateCommandOf(gate("g", "Gate", "z", "open", { orderType: "enum" }))).toBeUndefined();
    expect(gateCommandOf(gate("g", "Gate", "z", "open", { orderType: null }))).toBeUndefined();
  });
});
