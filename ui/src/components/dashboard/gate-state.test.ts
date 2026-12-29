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

  it("reads the same state under Sowel's opening_state, whatever the case (spec 127)", () => {
    const renamed = (value: string | null) => {
      const item = gate("g", "Gate", "z", value);
      return {
        ...item,
        dataBindings: item.dataBindings.map((d) =>
          d.category === "gate_state" ? { ...d, category: "opening_state" as const } : d,
        ),
      };
    };
    expect(gateStateOf(renamed("open"))).toBe("open");
    expect(gateStateOf(renamed("CLOSED"))).toBe("closed");
    expect(gateStateOf(renamed("unknown"))).toBe("unknown");
    expect(gateStateOf(renamed(null))).toBe("unknown");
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
