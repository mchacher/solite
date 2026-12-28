// Ported from Sowel src/shared/measure-categories.ts (spec 245), the part the page needs.
import type { DataCategory } from "../types";

/** What a temperature reading may measure. The first one is the room's air. */
const TEMPERATURE_CATEGORIES: readonly DataCategory[] = [
  "temperature",
  "temperature_outdoor",
  "temperature_water",
  "temperature_soil",
  "temperature_device",
  "temperature_other",
];

/** What a humidity reading may measure. The first one is the room's air. */
const HUMIDITY_CATEGORIES: readonly DataCategory[] = [
  "humidity",
  "humidity_outdoor",
  "humidity_soil",
  "humidity_other",
];

/**
 * The categories an owner may choose between for a reading of this one, or null when its meaning
 * is not theirs to change (a power, a pool's water).
 */
export function measureChoices(category: DataCategory): readonly DataCategory[] | null {
  for (const family of [TEMPERATURE_CATEGORIES, HUMIDITY_CATEGORIES]) {
    if (family.includes(category)) return family;
  }
  return null;
}
