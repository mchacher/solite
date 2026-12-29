// One contract per equipment type (spec 127; Sowel's spec 271, `src/shared/equipment-contracts.ts`):
// the roles of its bindings, and what each reads and accepts. The table is the core's
// (`crates/core/src/equipments/contracts.rs`), written to the JSON file by its test
// `binding_plans.rs`: never edited here.
import type { EquipmentType } from "../types";
import table from "./equipment-contracts.json";

export interface ContractRole {
  /** The binding's alias: never renamed. */
  role: string;
  data?: readonly string[];
  orders?: readonly string[];
  /** The device keys that say the role when the category does not. */
  keys?: readonly string[];
  /** The reading keeps its device's key as alias. It is the whole device's, not a channel's. */
  ownKey?: true;
  /** What the equipment draws beside its job: not bound when another equipment reads it. */
  ownUse?: true;
}

export interface EquipmentContract {
  /** The whole device, one output of a relay that has several (decision D148), or one channel. */
  source: "device" | "output" | "channel";
  /** Taken besides the roles: the `generic` readings, or those and every order. */
  besides?: "readings" | "all";
  roles: readonly ContractRole[];
}

/** The types with a contract, in the order the form lists them. */
export const CONTRACTS = table.types as Partial<Record<EquipmentType, EquipmentContract>>;
export const CONTRACT_TYPES = Object.keys(CONTRACTS) as EquipmentType[];

/** The types one equipment takes this part of a device for. */
export const typesFrom = (source: EquipmentContract["source"]): ReadonlySet<EquipmentType> =>
  new Set(CONTRACT_TYPES.filter((type) => CONTRACTS[type]?.source === source));

/** The alias a category gives on a type whose contract does not have it. */
const USUAL_NAMES: Partial<Record<string, string>> = table.names;

const contractOf = (type: string): EquipmentContract | undefined =>
  CONTRACTS[type as EquipmentType];

/** The role a category plays on a type, `generic` never saying one. */
export const roleOf = (type: string, side: "data" | "orders", category: string | undefined) =>
  category === undefined || category === "generic"
    ? undefined
    : contractOf(type)?.roles.find((r) => r[side]?.includes(category));

/** Whether a type may bind the data of this category. */
export function isRelevantData(category: string, type: string): boolean {
  const contract = contractOf(type);
  if (category === "generic" && contract?.besides) return true;
  return contract?.roles.some((r) => r.data?.includes(category)) ?? false;
}

/** Whether a type binds this category as a reading of the whole device, under the device's key. */
export function isOwnReading(category: string, type: string): boolean {
  return contractOf(type)?.roles.some((r) => r.ownKey && r.data?.includes(category)) ?? false;
}

/** Whether this category is what an equipment of the type draws, beside its job. */
export function isOwnUse(category: string, type: string): boolean {
  return contractOf(type)?.roles.some((r) => r.ownUse && r.data?.includes(category)) ?? false;
}

/** The categories of an order whose key may speak for it: none, or an on/off. */
const TOLD_BY_KEY: readonly string[] = ["generic", "light_toggle", "toggle_power"];

/**
 * Whether a type may bind an order by its key: the `state` of a shutter's module is no command of a
 * heater (Sowel's rule).
 */
export function isRelevantOrder(key: string, type: string, category?: string | null): boolean {
  const contract = contractOf(type);
  if (contract?.besides === "all") return true;
  if (category && !TOLD_BY_KEY.includes(category)) return false;
  return contract?.roles.some((r) => r.keys?.includes(key)) ?? false;
}

/** A thermostat's boolean run state is bound under this alias (Sowel's `THERMOSTAT_STATE_ALIAS`). */
export const THERMOSTAT_STATE_ALIAS = "state";

/**
 * The alias of a device's key on a type. Priority: a thermostat's boolean power reading; the
 * category, by the type's contract then by its usual name; the key, by the contract; the key itself.
 */
export function resolveAlias(
  key: string,
  type: string,
  side: "data" | "orders",
  category?: string,
  valueType?: string,
): string {
  if (type === "thermostat" && category === "power" && valueType === "boolean") {
    return THERMOSTAT_STATE_ALIAS;
  }
  const role = roleOf(type, side, category);
  if (role) return role.ownKey ? key : role.role;
  return (
    (category !== undefined ? USUAL_NAMES[category] : undefined) ??
    contractOf(type)?.roles.find((r) => r.keys?.includes(key))?.role ??
    key
  );
}
