import { describe, expect, it, vi } from "vitest";
import { dataBinding, equipment, orderBinding } from "../test-utils";
import type { EquipmentWithDetails, OrderBindingWithDetails } from "../types";
import {
  countsAsLit,
  dimmerSends,
  lightRelay,
  relayIsOn,
  sendAll,
  switchSends,
} from "./light-modules";

/** A light of one module per entry: its reading, its dimmer's scale, or the plug that meters it. */
function lamp(
  modules: { on?: unknown; scale?: [number, number]; ofPlug?: true }[],
  offline: string[] = [],
): EquipmentWithDetails {
  const suffix = (i: number) => (i === 0 ? "" : `_${i + 1}`);
  return equipment("l", "Lamp", "light_dimmable", "z", {
    dataBindings: modules.map((m, i) =>
      dataBinding(`state${suffix(i)}`, "on_off_state", m.on ?? false, {
        deviceId: `d${i}`,
        key: "state",
      }),
    ),
    orderBindings: modules.flatMap((m, i) => {
      const orders: OrderBindingWithDetails[] = [
        orderBinding("l", `state${suffix(i)}`, "boolean", {
          category: "toggle_power",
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

/** The relay a surface shows, "own rule" when it keeps its first reading. */
const shown = (light: EquipmentWithDetails) => {
  const [on, off] = [lightRelay(light, true), lightRelay(light, false)];
  return on === off ? on : "own rule";
};

const press = (light: EquipmentWithDetails, on: boolean) =>
  switchSends(light, { alias: "state", value: on ? "ON" : "OFF" }, on).map((s) => [
    s.alias,
    s.value,
  ]);

describe("a light on several modules", () => {
  it("is on when one module is, and an offline one counts only when all are", () => {
    expect(shown(lamp([{ on: false }, { on: true }]))).toBe(true);
    expect(shown(lamp([{ on: false }, { on: true }], ["d1"]))).toBe(false);
    expect(shown(lamp([{ on: true }, { on: true }], ["d0", "d1"]))).toBe(true);
    expect(countsAsLit(lamp([{ on: false }, { on: true }]))).toBe(true);
  });

  it("is unknown, never off, when no module that counts says on or off", () => {
    expect(shown(lamp([{ on: "?" }, { on: "?" }]))).toBeNull();
    // The one online never reported, the other is offline and frozen, either way round.
    for (const frozen of [true, false]) {
      expect(shown(lamp([{ on: "?" }, { on: frozen }], ["d1"]))).toBeNull();
      expect(shown(lamp([{ on: frozen }, { on: "?" }], ["d0"]))).toBeNull();
      expect(relayIsOn(lamp([{ on: frozen }, { on: "?" }], ["d0"]))).toBe(false);
    }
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
    expect(shown(lamp([{ ofPlug: true }, { on: true }]))).toBe("own rule");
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
    expect(shown(lamp([{ on: true }]))).toBe("own rule");
  });

  it("sends one order at a time, in order: the box refuses a third at once", async () => {
    let inFlight = 0;
    const done: string[] = [];
    const execute = async (alias: string) => {
      if (++inFlight > 1) throw new Error("Busy");
      await new Promise((resolve) => setTimeout(resolve, 1));
      inFlight--;
      done.push(alias);
    };
    await sendAll(
      switchSends(lamp([{}, {}, {}]), { alias: "state", value: "OFF" }, false),
      execute,
    );
    expect(done).toEqual(["state_2", "state_3", "state"]);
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
