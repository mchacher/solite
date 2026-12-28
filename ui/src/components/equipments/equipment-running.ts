// Subset of Sowel ui/src/components/equipments/equipment-running.ts (Sowel commit 5da84dc1, UI
// 1.87.0): the thirteen types of the box that run (spec 084 added the water heater, the heater and
// the water valve, spec 091 the pool pump, spec 094 the ventilation: running at V1 or V2; cut: heat
// pump, EV and the others).
import type { EquipmentWithDetails } from "../../types";
import { thermostatPowerStateBinding } from "../../lib/thermostat-state";
import { isHeaterRunning, resolveHeaterState } from "../../lib/heater-contract";
import { relayStateOn } from "./bindingUtils";
import { vmcSpeedOf } from "./vmcSpeed";
import { lightIsOn } from "../../lib/light-modules";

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
    case "pool_pump":
    case "water_heater":
      // A light on several modules runs when one of them does (spec 122).
      return lightIsOn(equipment) ?? relayStateOn(bindings);
    // Spec 217 in Sowel: the comfort mode, the relay off. A relay with no reading is unknown, so
    // not running (#1331).
    case "heater":
      return isHeaterRunning(resolveHeaterState(bindings));
    case "thermostat":
      return thermostatPowerStateBinding(bindings)?.value === true;
    case "vmc": {
      const speed = vmcSpeedOf(equipment);
      return speed !== null && speed !== "off";
    }
    default:
      return false;
  }
}
