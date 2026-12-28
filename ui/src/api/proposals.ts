// Solite's own (spec 063, no Sowel counterpart): what the box proposes after a pairing. The
// equipment a device suggests, and the recipes of the catalogue that fit a room.
import { API_BASE, fetchJSON } from "./client";
import type { EquipmentType } from "../types";

/** `GET /devices/:id/equipment-proposal`: the type and the bindings to make, none created yet. */
export interface EquipmentProposal {
  type: EquipmentType;
  name: string;
  dataBindings: { deviceDataId: string; alias: string }[];
  orderBindings: { deviceOrderId: string; alias: string }[];
  /** A relay proposed as `switch`: the other types it can be made, each with its bindings. */
  otherTypes?: Pick<EquipmentProposal, "type" | "dataBindings" | "orderBindings">[];
  /** A relay with two outputs or more: one more equipment per other output (spec 093). */
  more?: EquipmentProposal[];
}

/** `GET /zones/:id/recipe-proposals`: a recipe of the catalogue that fits the room. */
export interface RecipeProposal {
  recipeId: string;
  name: string;
  description: string;
  icon?: string;
  /** `owner/name`, what `POST /plugins/install` takes. */
  repo: string;
  installed: boolean;
  /** The instance's settings made from the room; `null` until the recipe is installed. */
  params: Record<string, unknown> | null;
}

export async function getEquipmentProposal(deviceId: string): Promise<EquipmentProposal> {
  return fetchJSON<EquipmentProposal>(`${API_BASE}/devices/${deviceId}/equipment-proposal`);
}

export async function getRecipeProposals(zoneId: string): Promise<RecipeProposal[]> {
  return fetchJSON<RecipeProposal[]>(`${API_BASE}/zones/${zoneId}/recipe-proposals`);
}
