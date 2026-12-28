import { describe, expect, it, vi } from "vitest";
import { dataBinding, equipment, orderBinding } from "../test-utils";
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../types";
import { countsAsLit, dimmerSends, lightIsOn, sendAll, switchSends } from "./light-modules";

/** A light of one module per entry: its reading, its dimmer's scale, or the plug that meters it. */
function lamp(
  modules: { on?: unknown; scale?: [number, number]; ofPlug?: true }[],
  offline: string[] = [],
): EquipmentWithDetails {
  const suffix = (i: number) => (i === 0 ? "" : `_${i + 1}`);
  return equipment("l", "Lamp", "light_dimmable", "z", {
    dataBindings: modules.map((m, i) =>
      dataBinding(`state${suffix(i)}`, "light_state", m.on ?? false, {
        deviceId: `d${i}`,
        key: "state",
      }),
    ),
    orderBindings: modules.flatMap((m, i) => {
      const orders: OrderBindingWithDetails[] = [
        orderBinding("l", `state${suffix(i)}`, "boolean", {
          category: "light_toggle",
          deviceId: `d${i}`,
          key: "state",
          ofPlug: m.ofPlug,
        }),
      ];
      if (m.scale) {
        orders.push(
          orderBinding("l", `brightness${suffix(i)}`, "number", {
            category: "set_brightness",
            deviceId: `d${i}`,
            min: m.scale[0],
            max: m.scale[1],
          }),
        );
      }
      return orders;
    }),
    statusReason: {
      offlineDevices: [],
      offlineDeviceIds: offline,
      staleBindings: [],
      offlineSince: null,
    },
  });
}

const press = (light: EquipmentWithDetails, on: boolean) =>
  switchSends(light, { alias: "state", value: on ? "ON" : "OFF" }, on).map((s) => [
    s.alias,
    s.value,
  ]);

describe("a light on several modules", () => {
  it("is on when one module is, and an offline one counts only when all are", () => {
    expect(lightIsOn(lamp([{ on: false }, { on: true }]))).toBe(true);
    expect(lightIsOn(lamp([{ on: false }, { on: true }], ["d1"]))).toBe(false);
    expect(lightIsOn(lamp([{ on: true }, { on: true }], ["d0", "d1"]))).toBe(true);
    expect(countsAsLit(lamp([{ on: false }, { on: true }]))).toBe(true);
  });

  it("has no answer with no reading: the surface keeps its own rule", () => {
    expect(lightIsOn(lamp([{ on: "?" }, { on: "?" }]))).toBeUndefined();
  });

  it("drives every module, an OFF ending with the first", () => {
    expect(press(lamp([{}, {}]), true)).toEqual([
      ["state", "ON"],
      ["state_2", "ON"],
    ]);
    expect(press(lamp([{}, {}]), false)).toEqual([
      ["state_2", "OFF"],
      ["state", "OFF"],
    ]);
  });

  it("leaves the metering plug out, whichever comes first", () => {
    expect(press(lamp([{}, { ofPlug: true }]), true)).toEqual([["state", "ON"]]);
    expect(press(lamp([{ ofPlug: true }, {}, {}]), false)).toEqual([["state", "OFF"]]);
    expect(lightIsOn(lamp([{ ofPlug: true }, { on: true }]))).toBeUndefined();
  });

  it("gives each dimmer the same share of its scale, never its minimum", () => {
    const light = lamp([{ scale: [0, 254] }, { scale: [0, 100] }]);
    expect(dimmerSends(light, { alias: "brightness", value: 64 })).toEqual([
      { alias: "brightness", value: 64 },
      { alias: "brightness_2", value: 25 },
    ]);
    expect(dimmerSends(light, { alias: "brightness", value: 1 })[1].value).toBe(1);
  });

  it("sends one order for one module, as before", () => {
    expect(press(lamp([{ scale: [0, 254] }]), true)).toEqual([["state", "ON"]]);
    expect(lightIsOn(lamp([{ on: true }]))).toBeUndefined();
  });

  it("tries every send and throws the first failure", async () => {
    const execute = vi.fn(async (alias: string) => {
      if (alias === "state") throw new Error("no answer");
    });
    await expect(
      sendAll(switchSends(lamp([{}, {}]), { alias: "state", value: "ON" }, true), execute),
    ).rejects.toThrow("no answer");
    expect(execute).toHaveBeenCalledTimes(2);
  });
});
