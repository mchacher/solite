// Solite's own small file (spec 091): the gate's state and the words of a press, from Sowel's
// `ui/src/components/dashboard/gate-confirm.ts` (commit e706a146): `GateState`, `gateStateOf` and
// `gateActionOf` unchanged. Cut: the confirmation (`requireConfirmation`, the slide, the dialog) and
// the multi-action buttons (`gateValueLabel`): the box has neither.
import type { EquipmentWithDetails } from "../../types";
import { findOrderByCategory } from "../equipments/bindingUtils";

/** What `gate_state` can read (equipment-manager): no sensor, or no report yet, is `unknown`. */
export type GateState = "open" | "closed" | "unknown";

/** The gate's state, by category whatever the alias: the box's virtual `gate_state` binding. */
export function gateStateOf(equipment: EquipmentWithDetails): GateState {
  const value = equipment.dataBindings.find((db) => db.category === "gate_state")?.value;
  return value === "open" || value === "closed" ? value : "unknown";
}

/** What a press is about to do, in the words the buttons use. */
export type GateAction = "open" | "close" | "operate";

/**
 * The action a press asks for: an impulse sends nothing, and the state says what it will do (an
 * open gate is about to close, a closed one to open); with no state the press "operates" the gate.
 */
export function gateActionOf(gateState: GateState): GateAction {
  return gateState === "open" ? "close" : gateState === "closed" ? "open" : "operate";
}

/**
 * The gate's one command: its `command` order (or the `gate_trigger` category), only when it is a
 * boolean (Solite's relay orders are) and the gate is enabled. An order of another type (an enum
 * with OPEN, CLOSE and STOP: the multi-action gate) gets no button.
 */
export function gateCommandOf(equipment: EquipmentWithDetails) {
  if (!equipment.enabled) return undefined;
  const order = findOrderByCategory(equipment.orderBindings, ["gate_trigger"], ["command"]);
  return order && order.type === "boolean" ? order : undefined;
}
