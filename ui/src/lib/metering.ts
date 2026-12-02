// Subset of Sowel ui/src/lib/metering.ts (origin/main cb595679, spec 096): `isSubmeterEquipment`
// and what it needs. Cut: `isMeteringSwitch`, `derivesEnergyFromPower` and `countsLocalProduction`
// (nothing in the box reads them).
import type { EquipmentWithDetails } from "../types";

/**
 * Types that carry a power/energy channel but must never count as a consumption
 * submeter (#523): the grid total and the two production surfaces. Mirror of
 * NON_SUBMETER_TYPES in src/equipments/metering.ts.
 */
export const NON_SUBMETER_TYPES: ReadonlySet<string> = new Set([
  "main_energy_meter",
  "energy_production_meter",
  "solar_panel",
  "electric_vehicle",
]);

/** A meaningful, NUMERIC power/energy channel (#523): a boolean on/off reading
 *  mis-categorised as `power` (a media_player, a thermostat's own switch) is a
 *  STATE, not a measurement, and must not enrol as a submeter. */
function hasMeteringBinding(eq: EquipmentWithDetails): boolean {
  return eq.dataBindings.some(
    (b) =>
      (b.category === "power" ||
        b.category === "energy" ||
        b.alias === "power" ||
        b.alias === "energy") &&
      b.type === "number",
  );
}

export function isSubmeterEquipment(eq: EquipmentWithDetails): boolean {
  if (NON_SUBMETER_TYPES.has(eq.type)) return false;
  // A declared energy_meter qualifies on type alone (card renders at 0, #527).
  return eq.type === "energy_meter" || hasMeteringBinding(eq);
}
