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
    dataBindings: [dataBinding("state", "on_off_state", on, { equipmentId: id })],
    orderBindings: [orderBinding(id, "state", "enum", { category: "toggle_power" })],
  });
}

/** A water heater on a relay (spec 084): `state`, plus the water temperature and the power when given. */
export function waterHeater(
  id = "wh",
  name = "Boiler",
  zoneId = "z",
  on = false,
  readings: { waterTemperature?: number; power?: number } = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, "water_heater", zoneId, {
    dataBindings: [
      dataBinding("state", "on_off_state", on, { equipmentId: id }),
      ...(readings.waterTemperature !== undefined
        ? [
            dataBinding("water_temperature", "temperature_water", readings.waterTemperature, {
              equipmentId: id,
              unit: "°C",
            }),
          ]
        : []),
      ...(readings.power !== undefined
        ? [
            dataBinding("power", "power", readings.power, {
              equipmentId: id,
              unit: "W",
              lastUpdated: new Date().toISOString(),
            }),
          ]
        : []),
    ],
    orderBindings: [orderBinding(id, "state", "enum", { category: "toggle_power" })],
  });
}

/** A relay heater (spec 084): ON is eco, OFF is comfort; `state` null is no reading. */
export function heater(
  id = "he",
  name = "Radiator",
  zoneId = "z",
  state: boolean | string | null = false,
  enumValues?: string[],
): EquipmentWithDetails {
  return equipmentOf(id, name, "heater", zoneId, {
    dataBindings:
      state === null ? [] : [dataBinding("state", "on_off_state", state, { equipmentId: id })],
    orderBindings: [
      orderBinding(id, "state", "enum", {
        category: "toggle_power",
        ...(enumValues ? { enumValues } : {}),
      }),
    ],
  });
}

/** A water valve (spec 084): a plain on/off, open when `state` is on. */
export function waterValve(
  id = "va",
  name = "Garden valve",
  zoneId = "z",
  open = false,
): EquipmentWithDetails {
  return equipmentOf(id, name, "water_valve", zoneId, {
    dataBindings: [dataBinding("state", "on_off_state", open, { equipmentId: id })],
    orderBindings: [orderBinding(id, "state", "enum", { category: "valve_toggle" })],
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

/**
 * An energy meter (spec 091): a `power` binding (none when `power` is null) (updated now unless `updatedAt` says otherwise) and
 * an `energy` binding holding whatever the test wants, to show no surface reads it.
 */
export function energyMeter(
  id = "em",
  name = "Meter",
  zoneId = "z",
  power: number | boolean | null = 1257,
  options: {
    type?: "energy_meter" | "main_energy_meter" | "energy_production_meter";
    energy?: number;
    updatedAt?: string | null;
    stale?: boolean;
  } = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, options.type ?? "energy_meter", zoneId, {
    dataBindings: [
      ...(power === null
        ? []
        : [
            dataBinding("power", "power", power, {
              equipmentId: id,
              unit: "W",
              lastUpdated:
                options.updatedAt === undefined ? new Date().toISOString() : options.updatedAt,
              ...(options.stale ? { stale: true } : {}),
            }),
          ]),
      ...(options.energy !== undefined
        ? [dataBinding("energy", "energy", options.energy, { equipmentId: id, unit: "kWh" })]
        : []),
    ],
    orderBindings: [],
  });
}

/** An appliance (spec 091): an optional power and an optional `state` word. */
export function appliance(
  id = "ap",
  name = "Washer",
  zoneId = "z",
  readings: { power?: number | boolean; state?: string } = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, "appliance", zoneId, {
    dataBindings: [
      ...(readings.power !== undefined
        ? [
            dataBinding("power", "power", readings.power, {
              equipmentId: id,
              unit: "W",
              lastUpdated: new Date().toISOString(),
            }),
          ]
        : []),
      ...(readings.state !== undefined
        ? [dataBinding("state", "generic", readings.state, { equipmentId: id })]
        : []),
    ],
    orderBindings: [],
  });
}

/** An awning (spec 091): a position (`null` is no reading), the shutter's orders. */
export function awning(
  id = "aw",
  name = "Awning",
  zoneId = "z",
  position: number | null = 50,
  enumValues: string[] | undefined = ["OPEN", "CLOSE", "STOP"],
  withOrders = true,
): EquipmentWithDetails {
  return equipmentOf(id, name, "awning", zoneId, {
    dataBindings: [dataBinding("position", "shutter_position", position, { equipmentId: id })],
    orderBindings: withOrders
      ? [
          orderBinding(id, "state", "enum", {
            category: "shutter_move",
            ...(enumValues ? { enumValues } : {}),
          }),
          orderBinding(id, "position", "number", { category: "set_shutter_position" }),
        ]
      : [],
  });
}

/** A door (spec 091): an end-state word aliased `state` and/or a position. */
export function door(
  id = "do",
  name = "Garage door",
  zoneId = "z",
  readings: { word?: string; position?: number | null } = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, "door", zoneId, {
    dataBindings: [
      ...(readings.word !== undefined
        ? [dataBinding("state", "generic", readings.word, { equipmentId: id, type: "text" })]
        : []),
      ...(readings.position !== undefined
        ? [dataBinding("position", "shutter_position", readings.position, { equipmentId: id })]
        : []),
    ],
    orderBindings: [
      orderBinding(id, "state", "enum", {
        category: "shutter_move",
        enumValues: ["OPEN", "CLOSE", "STOP"],
      }),
    ],
  });
}

/**
 * A gate (spec 091): the box's virtual `state` binding first (category `opening_state`), and one
 * `command` order (a boolean relay order by default, an enum for the multi-action gate, none when
 * `orderType` is null).
 */
export function gate(
  id = "ga",
  name = "Gate",
  zoneId = "z",
  state: string | null = "closed",
  options: { orderType?: "boolean" | "enum" | null; enabled?: boolean } = {},
): EquipmentWithDetails {
  const orderType = options.orderType === undefined ? "boolean" : options.orderType;
  return equipmentOf(id, name, "gate", zoneId, {
    enabled: options.enabled ?? true,
    dataBindings: [
      dataBinding("state", "opening_state", state, {
        id: `virtual:gate_state:${id}`,
        equipmentId: id,
        deviceDataId: "",
        deviceId: "",
        deviceName: "",
        key: "gate_state",
        type: "enum",
      }),
    ],
    orderBindings:
      orderType === null
        ? []
        : [
            orderBinding(id, "command", orderType, {
              category: "toggle_power",
              ...(orderType === "enum" ? { enumValues: ["OPEN", "CLOSE", "STOP"] } : {}),
            }),
          ],
  });
}

/**
 * A ventilation (spec 094). `low` and `high` are the relays' states (`null`: that relay has no
 * state binding; `"absent"` for `high`: no high-speed relay at all, a one-relay ventilation).
 */
export function vmc(
  id = "vm",
  name = "Ventilation",
  zoneId = "z",
  low: boolean | null = false,
  high: boolean | null | "absent" = false,
  extra: Partial<EquipmentWithDetails> = {},
): EquipmentWithDetails {
  return equipmentOf(id, name, "vmc", zoneId, {
    dataBindings: [
      ...(low === null ? [] : [dataBinding("low", "on_off_state", low, { equipmentId: id })]),
      ...(high === null || high === "absent"
        ? []
        : [dataBinding("high", "on_off_state", high, { equipmentId: id })]),
    ],
    orderBindings: [
      orderBinding(id, "low", "boolean", { category: "toggle_power" }),
      ...(high === "absent"
        ? []
        : [orderBinding(id, "high", "boolean", { category: "toggle_power" })]),
    ],
    ...extra,
  });
}

/** A pool pump on a relay (spec 091): `state` and its order (none when `withOrder` is false). */
export function poolPump(
  id = "pp",
  name = "Pump",
  zoneId = "z",
  on = false,
  withOrder = true,
): EquipmentWithDetails {
  return equipmentOf(id, name, "pool_pump", zoneId, {
    dataBindings: [dataBinding("state", "on_off_state", on, { equipmentId: id })],
    orderBindings: withOrder
      ? [orderBinding(id, "state", "enum", { category: "toggle_power" })]
      : [],
  });
}

/** A pool cover (spec 091): a position (`null` is no reading), the virtual `cover_state` first. */
export function poolCover(
  id = "pc",
  name = "Cover",
  zoneId = "z",
  position: number | null = 40,
  enumValues = ["OPEN", "CLOSE", "STOP"],
): EquipmentWithDetails {
  const coverState =
    position === null ? null : position <= 5 ? "CLOSED" : position >= 95 ? "OPEN" : "PARTIAL";
  return equipmentOf(id, name, "pool_cover", zoneId, {
    dataBindings: [
      dataBinding("cover_state", "opening_state", coverState, {
        id: `virtual:cover_state:${id}`,
        equipmentId: id,
        deviceDataId: "",
        deviceId: "",
        deviceName: "",
        key: "cover_state",
        type: "enum",
      }),
      dataBinding("position", "shutter_position", position, { equipmentId: id }),
    ],
    orderBindings: [
      orderBinding(id, "state", "enum", { category: "shutter_move", enumValues }),
      orderBinding(id, "position", "number", { category: "set_shutter_position" }),
    ],
  });
}
