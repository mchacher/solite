// The heater contract in subset (spec 084): the relay wiring of Sowel's spec 217.
import { describe, expect, it } from "vitest";
import { heaterModeOrder, isHeaterRunning, relayMode, resolveHeaterState } from "./heater-contract";

const stateOf = (value?: unknown) =>
  resolveHeaterState(value === undefined ? [] : [{ alias: "state", value }]);

describe("resolveHeaterState, the relay wiring", () => {
  it("reads the relay on as eco and off as comfort", () => {
    expect(stateOf(true)).toMatchObject({ wiring: "relay", mode: "eco" });
    expect(stateOf(false)).toMatchObject({ wiring: "relay", mode: "comfort" });
  });

  it("reads the strings ON and OFF as such, in any case", () => {
    expect(stateOf("ON").mode).toBe("eco");
    expect(stateOf("OFF").mode).toBe("comfort");
    expect(stateOf("on").mode).toBe("eco");
    expect(stateOf("off").mode).toBe("comfort");
  });

  it("is unknown for a missing reading, never comfort", () => {
    expect(stateOf().mode).toBeNull();
    expect(stateOf(null).mode).toBeNull();
    expect(stateOf("unavailable").mode).toBeNull();
    expect(relayMode(1)).toBeNull();
  });

  it("finds the reading by the alias state or the category on_off_state", () => {
    expect(resolveHeaterState([{ alias: "R1", category: "on_off_state", value: true }]).mode).toBe(
      "eco",
    );
    expect(
      resolveHeaterState([{ alias: "power", category: "power", value: true }]).mode,
    ).toBeNull();
  });

  it("offers comfort and eco, and runs only in comfort", () => {
    expect(stateOf(true).modes).toEqual(["comfort", "eco"]);
    expect(isHeaterRunning(stateOf(false))).toBe(true);
    expect(isHeaterRunning(stateOf(true))).toBe(false);
    expect(isHeaterRunning(stateOf())).toBe(false);
  });
});

describe("heaterModeOrder", () => {
  it("sends the relay's on for eco and off for comfort, in the spelling of its enum", () => {
    const orders = [
      { alias: "state", category: "toggle_power" as const, enumValues: ["on", "off"] },
    ];
    expect(heaterModeOrder(orders, "eco")).toEqual({ alias: "state", value: "on" });
    expect(heaterModeOrder(orders, "comfort")).toEqual({ alias: "state", value: "off" });
  });

  it("falls back to ON and OFF with no enum, and to the state alias with no category", () => {
    expect(heaterModeOrder([{ alias: "state" }], "eco")).toEqual({ alias: "state", value: "ON" });
    expect(heaterModeOrder([{ alias: "state" }], "comfort")).toEqual({
      alias: "state",
      value: "OFF",
    });
  });

  it("is null for a heater with no on/off order", () => {
    expect(heaterModeOrder([{ alias: "brightness" }], "eco")).toBeNull();
  });
});
