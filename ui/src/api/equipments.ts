// Ported from Sowel ui/src/api/equipments.ts (Sowel commit 5da84dc1, UI 1.87.0). Cuts: everything but `getEquipments`, `createEquipment`, `addDataBinding`, `setDataBindingCategory`, `removeDataBinding`, `addOrderBinding`, `removeOrderBinding`, `updateEquipment` (`enabled` included), `deleteEquipment` and `executeEquipmentOrder`; `getEquipment` is not needed (the store holds every equipment).
import type {
  DataBinding,
  DataCategory,
  Equipment,
  EquipmentType,
  EquipmentWithDetails,
  OrderBinding,
} from "../types";
import { fetchJSON, API_BASE } from "./client";

// ============================================================
// Equipments
// ============================================================

export async function getEquipments(): Promise<EquipmentWithDetails[]> {
  return fetchJSON<EquipmentWithDetails[]>(`${API_BASE}/equipments`);
}

// The bindings are created one by one from the plan computed in the browser, as Sowel's interface
// does (decision D30): `addDataBinding` and `addOrderBinding`, after `createEquipment`. The API's
// `deviceIds` (every key bound) is for its other clients.
export async function createEquipment(data: {
  name: string;
  type: EquipmentType;
  zoneId: string;
}): Promise<EquipmentWithDetails> {
  return fetchJSON<EquipmentWithDetails>(`${API_BASE}/equipments`, {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function addDataBinding(
  equipmentId: string,
  data: { deviceDataId: string; alias: string },
): Promise<DataBinding> {
  return fetchJSON<DataBinding>(`${API_BASE}/equipments/${equipmentId}/data-bindings`, {
    method: "POST",
    body: JSON.stringify(data),
  });
}

/** What a temperature or a humidity measures (spec 245); `null` goes back to the default. */
export async function setDataBindingCategory(
  equipmentId: string,
  bindingId: string,
  category: DataCategory | null,
): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/equipments/${equipmentId}/data-bindings/${bindingId}`, {
    method: "PATCH",
    body: JSON.stringify({ category }),
  });
}

export async function removeDataBinding(equipmentId: string, bindingId: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/equipments/${equipmentId}/data-bindings/${bindingId}`, {
    method: "DELETE",
  });
}

export async function addOrderBinding(
  equipmentId: string,
  data: { deviceOrderId: string; alias: string },
): Promise<OrderBinding> {
  return fetchJSON<OrderBinding>(`${API_BASE}/equipments/${equipmentId}/order-bindings`, {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function removeOrderBinding(equipmentId: string, bindingId: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/equipments/${equipmentId}/order-bindings/${bindingId}`, {
    method: "DELETE",
  });
}

export async function updateEquipment(
  id: string,
  data: { name?: string; zoneId?: string; enabled?: boolean },
): Promise<Equipment> {
  return fetchJSON<Equipment>(`${API_BASE}/equipments/${id}`, {
    method: "PUT",
    body: JSON.stringify(data),
  });
}

export async function deleteEquipment(id: string): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/equipments/${id}`, { method: "DELETE" });
}

export async function executeEquipmentOrder(
  equipmentId: string,
  alias: string,
  value: unknown,
): Promise<void> {
  return fetchJSON<void>(`${API_BASE}/equipments/${equipmentId}/orders/${alias}`, {
    method: "POST",
    body: JSON.stringify({ value }),
  });
}
