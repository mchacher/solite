// Subset of Sowel ui/src/components/equipments/equipment-running.ts (Sowel commit 5da84dc1, UI
// 1.87.0): the eight types of the box (cut: heater, valve, pump, VMC, EV and the others).
import type { EquipmentWithDetails } from "../../types";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { relayStateOn } from "./bindingUtils";

/**
 * Spec 208 (FR4): the equipment is running now, its tile takes the full colour of its family. Each
 * rule reads the same binding the equipment's control reads. Types with no running state
 * (openings, sensors, a button) are never running.
 */
export function isRunning(equipment: EquipmentWithDetails): boolean {
  const bindings = equipment.dataBindings;
  switch (equipment.type) {
    case "light_onoff":
    case "light_dimmable":
    case "light_color":
    case "switch":
      return relayStateOn(bindings);
    case "thermostat":
      return thermostatPowerStateBinding(bindings)?.value === true;
    default:
      return false;
  }
}
