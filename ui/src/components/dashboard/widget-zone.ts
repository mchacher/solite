// Solite's own file (spec 075): what Sowel's ZoneWidget.tsx, WidgetGrid.tsx and WidgetDetailSheet.tsx
// each keep a copy of, once. `WIDGET_FAMILY_TYPES` is Sowel's (src/shared/constants.ts:260-272)
// cut to the four families of the box; `getDescendantZoneIds` is Sowel's.
import type { EquipmentWithDetails, WidgetFamily, ZoneWithChildren } from "../../types";

/** The equipment types each zone tile family acts on. */
export const WIDGET_FAMILY_TYPES: Record<WidgetFamily, string[]> = {
  lights: ["light_onoff", "light_dimmable", "light_color"],
  shutters: ["shutter"],
  heating: ["thermostat"],
  sensors: ["sensor"],
};

/** The equipment types a tile can be added for (the twenty-one the box serves, specs 075 R2, 084, 091 and 094). */
export const DASHBOARD_EQUIPMENT_TYPES: readonly string[] = [
  "light_onoff",
  "light_dimmable",
  "light_color",
  "shutter",
  "thermostat",
  "sensor",
  "switch",
  "button",
  "water_heater",
  "heater",
  "water_valve",
  "energy_meter",
  "main_energy_meter",
  "energy_production_meter",
  "appliance",
  "awning",
  "door",
  "gate",
  "pool_pump",
  "pool_cover",
  "vmc",
];

/** The zone and the ids of every zone under it. */
export function getDescendantZoneIds(zone: ZoneWithChildren): string[] {
  const ids = [zone.id];
  for (const child of zone.children) {
    ids.push(...getDescendantZoneIds(child));
  }
  return ids;
}

/** The equipments of a zone tile: those of the zone and its sub-zones whose type is in the family. */
export function equipmentsOfZoneFamily(
  equipments: readonly EquipmentWithDetails[],
  zone: ZoneWithChildren | null,
  family: WidgetFamily | undefined,
): EquipmentWithDetails[] {
  if (!zone || !family) return [];
  const zoneIds = new Set(getDescendantZoneIds(zone));
  const types = WIDGET_FAMILY_TYPES[family] ?? [];
  return equipments.filter((eq) => zoneIds.has(eq.zoneId) && types.includes(eq.type));
}
