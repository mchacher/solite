// Ported from Sowel ui/src/components/dashboard/widget-utils.ts (commit e706a146). Cut: the types
// the box does not serve (awning, door, pool cover, heat pump, heater, VMC, EV charger, car).
/** Does this equipment type need a detail bottom sheet on mobile? */
export function needsDetailSheet(equipmentType: string): boolean {
  return ["light_dimmable", "light_color", "shutter", "thermostat"].includes(equipmentType);
}
