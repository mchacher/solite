// Ported from Sowel src/shared/binding-lookup.ts (spec 266, commit e31d6644): `pointsOf`,
// `findOrderByCategory` and `findDataByCategory`, unchanged. Then the roles Solite's screens look
// for, each said once here (spec 124): a tile, a row, a page or a sheet calls them and never
// searches the bindings for a light's or a cover's points by itself.
import type { DataCategory, OrderCategory } from "../types";

interface Point<C extends string = string> {
  alias: string;
  category?: C;
}

export interface Role<C extends string = string> {
  categories: readonly C[];
  aliases?: readonly string[];
  patterns?: readonly RegExp[];
}

/**
 * Every point that plays the role: those of the first step that has any (category, then alias,
 * then pattern), in the order of the list.
 */
export function pointsOf<C extends string, T extends Point<C>>(
  points: readonly T[],
  { categories, aliases = [], patterns = [] }: Role<C>,
): T[] {
  const steps: ((point: T) => boolean)[] = [
    ({ category }) => category !== undefined && categories.includes(category),
    ({ alias }) => aliases.includes(alias),
    ({ alias }) => patterns.some((pattern) => pattern.test(alias)),
  ];
  for (const plays of steps) {
    const found = points.filter(plays);
    if (found.length > 0) return found;
  }
  return [];
}

/** The first order that plays the role; `undefined`: the action is unavailable. */
export const findOrderByCategory = <T extends Point<OrderCategory>>(
  bindings: readonly T[],
  categories: readonly OrderCategory[],
  aliases?: readonly string[],
  patterns?: readonly RegExp[],
): T | undefined => pointsOf(bindings, { categories, aliases, patterns })[0];

/** The first reading that plays the role. */
export const findDataByCategory = <T extends Point<DataCategory>>(
  bindings: readonly T[],
  categories: readonly DataCategory[],
  aliases?: readonly string[],
  patterns?: readonly RegExp[],
): T | undefined => pointsOf(bindings, { categories, aliases, patterns })[0];

type Data = Point<DataCategory>;
type Order = Point<OrderCategory>;

/** Whether the relay of a light, a plug, a heater, a valve or a pump is on. */
export const relayStateBinding = <T extends Data>(data: readonly T[]): T | undefined =>
  findDataByCategory(data, ["light_state"], ["state"]);

/** The on/off order of the same types. */
export const relayOrder = <T extends Order>(orders: readonly T[]): T | undefined =>
  findOrderByCategory(
    orders,
    ["light_toggle", "toggle_power", "pool_pump_toggle", "valve_toggle"],
    ["state"],
  );

/** A light's level, and the order that sets it. */
export const brightnessBinding = <T extends Data>(data: readonly T[]): T | undefined =>
  findDataByCategory(data, ["light_brightness"], ["brightness"]);
export const brightnessOrder = <T extends Order>(orders: readonly T[]): T | undefined =>
  findOrderByCategory(orders, ["set_brightness"], ["brightness"]);

/** Where a shutter, an awning, a door or a pool cover stands. */
export const positionBinding = <T extends Data>(data: readonly T[]): T | undefined =>
  findDataByCategory(data, ["shutter_position"], ["position"]);
/**
 * What a zone's tile averages: by category only, as the zone's own orders, so that the tile speaks
 * of what its buttons reach.
 */
export const zoneBrightnessBinding = <T extends Data>(data: readonly T[]): T | undefined =>
  findDataByCategory(data, ["light_brightness"]);
export const zonePositionBinding = <T extends Data>(data: readonly T[]): T | undefined =>
  findDataByCategory(data, ["shutter_position"]);
/** The order that sends the same types to a position. */
export const positionOrder = <T extends Order>(orders: readonly T[]): T | undefined =>
  findOrderByCategory(orders, ["set_shutter_position"], ["position"], [/shutter\d*_position/]);
/** The order that opens, stops and closes them. */
export const moveOrder = <T extends Order>(orders: readonly T[]): T | undefined =>
  findOrderByCategory(orders, ["pool_cover_move", "shutter_move"], ["state"], [/shutter\d*_state/]);
