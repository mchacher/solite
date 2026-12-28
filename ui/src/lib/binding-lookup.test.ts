import { describe, expect, it } from "vitest";
import {
  brightnessBinding,
  brightnessOrder,
  findDataByCategory,
  findOrderByCategory,
  moveOrder,
  pointsOf,
  positionBinding,
  positionOrder,
  relayOrder,
  relayStateBinding,
  zoneBrightnessBinding,
  zonePositionBinding,
} from "./binding-lookup";
import type { DataCategory, OrderCategory } from "../types";

const data = (alias: string, category?: DataCategory) => ({ alias, category });
const order = (alias: string, category?: OrderCategory) => ({ alias, category });

describe("the point that plays a role", () => {
  it("is found by category before its alias, wherever it stands in the list", () => {
    const list = [data("state", "generic"), data("relay", "light_state")];
    expect(relayStateBinding(list)?.alias).toBe("relay");
  });

  it("is found by alias, then by pattern, when no category says it", () => {
    expect(relayStateBinding([data("other"), data("state")])?.alias).toBe("state");
    expect(positionBinding([data("position", "generic")])?.alias).toBe("position");
    expect(moveOrder([order("shutter2_state"), order("state")])?.alias).toBe("state");
    expect(moveOrder([order("lock"), order("shutter2_state")])?.alias).toBe("shutter2_state");
  });

  it("is none when nothing plays it", () => {
    expect(relayOrder([order("child_lock")])).toBeUndefined();
    expect(findDataByCategory([], ["power"])).toBeUndefined();
    expect(findOrderByCategory([order("state")], ["light_toggle"])).toBeUndefined();
  });

  it("gives every point of the first step that answers, in the list's order", () => {
    const list = [data("b", "power"), data("power"), data("a", "power")];
    const found = pointsOf<DataCategory, (typeof list)[number]>(list, {
      categories: ["power"],
      aliases: ["power"],
    });
    expect(found.map((p) => p.alias)).toEqual(["b", "a"]);
  });
});

// Each role of a light and of a cover: its category wins over its usual alias, which answers alone.
describe("each role", () => {
  const readings = [
    [relayStateBinding, "light_state", "state"],
    [brightnessBinding, "light_brightness", "brightness"],
    [positionBinding, "shutter_position", "position"],
  ] as const;
  const orders = [
    [relayOrder, "light_toggle", "state"],
    [relayOrder, "toggle_power", "state"],
    [relayOrder, "pool_pump_toggle", "state"],
    [relayOrder, "valve_toggle", "state"],
    [brightnessOrder, "set_brightness", "brightness"],
    [positionOrder, "set_shutter_position", "position"],
    [moveOrder, "shutter_move", "state"],
    [moveOrder, "pool_cover_move", "state"],
  ] as const;

  it.each(readings)("%o reads %s, else the alias %s", (find, category, alias) => {
    expect(find([data(alias, "generic"), data("own", category)])?.alias).toBe("own");
    expect(find([data("own"), data(alias, "generic")])?.alias).toBe(alias);
    expect(find([data("own", "generic")])).toBeUndefined();
  });

  it.each(orders)("%o sends %s, else the alias %s", (find, category, alias) => {
    expect(find([order(alias), order("own", category)])?.alias).toBe("own");
    expect(find([order("own"), order(alias)])?.alias).toBe(alias);
    expect(find([order("own")])).toBeUndefined();
  });

  it("is by category only for what a zone's tile averages", () => {
    expect(zoneBrightnessBinding([data("brightness")])).toBeUndefined();
    expect(zonePositionBinding([data("position")])).toBeUndefined();
    expect(zoneBrightnessBinding([data("b", "light_brightness")])?.alias).toBe("b");
    expect(zonePositionBinding([data("p", "shutter_position")])?.alias).toBe("p");
  });
});

// A screen with a rule of its own is how two surfaces came to disagree (issue #240). Any rule for
// the points of a light or a cover has to name their category: only these files may.
describe("the screens", () => {
  const CATEGORIES =
    /"(?:light_state|light_brightness|shutter_position|light_toggle|toggle_power|set_brightness|shutter_move|pool_cover_move|set_shutter_position)"/;
  const MAY_NAME_THEM = [
    "../types.ts",
    "./binding-lookup.ts",
    // The tables of what a type may bind, and the channels of a device in the form.
    "../components/equipments/bindingUtils.ts",
    "../components/equipments/equipment-type-meta.tsx",
    "./binding-candidates.ts",
    // The orders a key may speak for.
    "./equipment-contracts.ts",
    // The readings of one module of a light: every one, not the first.
    "./light-modules.ts",
    // Sowel's contract, unchanged: only a position that holds a number.
    "./door-state.ts",
    // The zone's own counts and orders, which go by category.
    "../components/dashboard/zone-sensors.ts",
    "../components/home/ZoneAggregationPills.tsx",
    // The examples of the tests.
    "../test-utils.ts",
    "../components/dashboard/tile-fixtures.ts",
  ];
  const sources = Object.entries(
    import.meta.glob<string>("../**/*.{ts,tsx}", { query: "?raw", import: "default", eager: true }),
  ).filter(([file]) => !/\.test\.tsx?$/.test(file));
  const filesWith = (text: RegExp) => sources.filter(([, s]) => text.test(s)).map(([file]) => file);

  it("name no category of a light or a cover", () => {
    expect(filesWith(CATEGORIES).sort()).toEqual([...MAY_NAME_THEM].sort());
  });

  it("do not take the first yes/no order for a switch", () => {
    expect(filesWith(/\.find\([^;]{0,200}?type === "boolean"/)).toEqual([
      "../components/equipments/bindingUtils.ts",
    ]);
  });
});
