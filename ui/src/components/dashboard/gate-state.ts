// Solite's own small file (spec 091): the gate's state and the words of a press, from Sowel's
// `ui/src/components/dashboard/gate-confirm.ts` (commit e706a146): `GateState`, `gateStateOf` and
// `gateActionOf`, the state read under Sowel's `opening_state` too (spec 127). Cut: the confirmation (`requireConfirmation`, the slide, the dialog) and
// the multi-action buttons (`gateValueLabel`): the box has neither.
import type { EquipmentWithDetails } from "../../types";
import { findDataByCategory, findOrderByCategory } from "../../lib/binding-lookup";

/** What a gate's state can read (equipment-manager): no sensor, or no report yet, is `unknown`. */
export type GateState = "open" | "closed" | "unknown";

/**
 * The gate's state, by category whatever the alias: the box's virtual binding, `gate_state` or
 * `opening_state` (Sowel's name for any thing that opens). Its words are compared without case.
 */
export function gateStateOf(equipment: EquipmentWithDetails): GateState {
  const value = findDataByCategory(equipment.dataBindings, ["opening_state", "gate_state"])?.value;
  const word = typeof value === "string" ? value.toLowerCase() : "";
  return word === "open" || word === "closed" ? word : "unknown";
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
