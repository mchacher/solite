// Test helpers of the dashboard's tiles (spec 075): the equipments of the box's served types, as
// the API gives them, and the widgets that show them.
import {
  dashboardWidget,
  dataBinding,
  equipment as equipmentOf,
  light,
  orderBinding,
  sensor,
} from "../../test-utils";
import type { DashboardWidget, EquipmentWithDetails, WidgetFamily } from "../../types";

export { dashboardWidget, light, sensor };

export function dimmable(
  id = "m",
  name = "Dimmer",
  zoneId = "z",
  extra: Partial<EquipmentWithDetails> = {},
): EquipmentWithDetails {
  const base = light(id, name, zoneId, true);
  return equipmentOf(id, name, "light_dimmable", zoneId, {
    dataBindings: [
      ...base.dataBindings,
      dataBinding("brightness", "light_brightness", 127, { equipmentId: id }),
    ],
    orderBindings: [
      ...base.orderBindings,
      orderBinding(id, "brightness", "number", { category: "set_brightness", min: 0, max: 254 }),
    ],
    ...extra,
  });
}

export function shutter(
  id = "sh",
  name = "Shutter",
  zoneId = "z",
  position = 40,
  enumValues = ["OPEN", "CLOSE", "STOP"],
): EquipmentWithDetails {
  return equipmentOf(id, name, "shutter", zoneId, {
    dataBindings: [dataBinding("position", "shutter_position", position, { equipmentId: id })],
    orderBindings: [
      orderBinding(id, "state", "enum", { category: "shutter_move", enumValues }),
      orderBinding(id, "position", "number", { category: "set_shutter_position" }),
    ],
  });
}

export function thermostat(
  id = "th",
  name = "Heating",
  zoneId = "z",
  extra: Partial<EquipmentWithDetails> = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, "thermostat", zoneId, {
    dataBindings: [
      dataBinding("temperature", "temperature", 20.5, { equipmentId: id, unit: "°C" }),
      dataBinding("setpoint", "setpoint", 21, { equipmentId: id, unit: "°C" }),
    ],
    orderBindings: [
      orderBinding(id, "setpoint", "number", { category: "set_setpoint", min: 16, max: 30 }),
    ],
    ...extra,
  });
}

export function plug(id = "p", name = "Plug", zoneId = "z", on = false): EquipmentWithDetails {
  return equipmentOf(id, name, "switch", zoneId, {
    dataBindings: [dataBinding("state", "light_state", on, { equipmentId: id })],
    orderBindings: [orderBinding(id, "state", "enum", { category: "light_toggle" })],
  });
}

export function button(id = "b", name = "Button", zoneId = "z"): EquipmentWithDetails {
  return equipmentOf(id, name, "button", zoneId, {
    dataBindings: [dataBinding("action", "action", "single", { equipmentId: id })],
  });
}

export function equipmentWidget(
  id: string,
  equipmentId: string,
  extra: Partial<DashboardWidget> = {},
): DashboardWidget {
  return dashboardWidget(id, { type: "equipment", equipmentId, ...extra });
}

export function zoneWidget(
  id: string,
  zoneId: string,
  family: WidgetFamily,
  extra: Partial<DashboardWidget> = {},
): DashboardWidget {
  return dashboardWidget(id, { type: "zone", zoneId, family, ...extra });
}
