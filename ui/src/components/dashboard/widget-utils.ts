// Ported from Sowel ui/src/components/dashboard/widget-utils.ts (commit e706a146). Cut: the types
// the box does not serve (heat pump, EV charger, car); spec 091 adds the awning, the door and
// the pool cover, which open the shutter's sheet on a phone; spec 094 adds the ventilation, which
// has a three-way speed selector, not a single toggle.
/** Does this equipment type need a detail bottom sheet on mobile? */
export function needsDetailSheet(equipmentType: string): boolean {
  return [
    "light_dimmable",
    "light_color",
    "shutter",
    "awning",
    "door",
    "pool_cover",
    "thermostat",
    "vmc",
  ].includes(equipmentType);
}
