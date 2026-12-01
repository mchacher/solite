// Subset of Sowel ui/src/components/equipments/equipment-running.ts (Sowel commit 5da84dc1, UI
// 1.87.0): the eleven types of the box (spec 084 added the water heater, the heater and the water
// valve; cut: pump, heat pump, VMC, EV and the others).
import type { EquipmentWithDetails } from "../../types";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { isHeaterRunning, resolveHeaterState } from "../../lib/heater-contract";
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
    case "water_valve":
    case "water_heater":
      return relayStateOn(bindings);
    // Spec 217 in Sowel: the comfort mode, the relay off. A relay with no reading is unknown, so
    // not running (#1331).
    case "heater":
      return isHeaterRunning(resolveHeaterState(bindings));
    case "thermostat":
      return thermostatPowerStateBinding(bindings)?.value === true;
    default:
      return false;
  }
}
