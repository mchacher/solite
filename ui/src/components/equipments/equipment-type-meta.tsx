// Ported from Sowel ui/src/components/equipments/equipment-type-meta.tsx (Sowel commit 5da84dc1, UI
// 1.87.0). Cut (specs 018, 027, 084, 091): everything but the twenty-one types that have Sowel's
// binding rules (`light_onoff`, `light_dimmable`, `light_color`, `shutter`, `sensor`, `switch`,
// `thermostat`, `button`, `water_heater`, `heater`, `water_valve`, `energy_meter`,
// `main_energy_meter`, `energy_production_meter`, `appliance`, `awning`, `door`, `gate`,
// `pool_pump`, `pool_cover`, `vmc`); the categories, icons and
// labels of those are Sowel's (the heater's `pilot_wire_mode` category left out, spec 084);
// Sowel's shutter icon (`ShutterClosedIcon`, a custom SVG) is Lucide's `Blinds`. The API accepts
// Sowel's ten other types: the form does not offer them, and shows one as written.
import {
  Blinds,
  CircleDot,
  DoorClosed,
  DoorOpen,
  Droplets,
  Fan,
  Gauge,
  Heater,
  Lightbulb,
  Palette,
  SunDim,
  Thermometer,
  ToggleLeft,
  Waves,
  WashingMachine,
  Zap,
} from "lucide-react";
import type { DataCategory, EquipmentType } from "../../types";
import { AwningIcon } from "../icons/AwningIcon";
import { WaterValveIcon } from "../icons/WaterValveIcon";
import type { DeviceWithData } from "../../api/devices";
import {
  CANDIDATE_BASED_TYPES,
  computeBindingCandidates,
  isThermostatDevice,
} from "../../lib/binding-candidates";

/** The equipment types the form offers: the twenty-one that have Sowel's binding rules. */
export const SOLITE_EQUIPMENT_TYPES: EquipmentType[] = [
  "light_onoff",
  "light_dimmable",
  "light_color",
  "shutter",
  "sensor",
  "switch",
  "thermostat",
  "button",
  "water_heater",
  "heater",
  "water_valve",
  "energy_meter",
  "main_energy_meter",
  "energy_production_meter",
  "appliance",
  "awning",
  "door",
  "gate",
  "pool_pump",
  "pool_cover",
  "vmc",
];

export const EQUIPMENT_TYPE_CATEGORIES: Partial<Record<EquipmentType, DataCategory[]>> = {
  light_onoff: ["on_off_state"],
  light_dimmable: ["on_off_state", "light_brightness"],
  light_color: ["on_off_state", "light_brightness", "light_color"],
  shutter: ["shutter_position"],
  switch: ["on_off_state"],
  // Spec 135 in Sowel: the on/off relay is the discriminator, the water temperature an extra.
  water_heater: ["on_off_state"],
  // Sowel's list without `pilot_wire_mode` (spec 084: the pilot wire is not ported).
  heater: ["generic", "on_off_state"],
  // Sowel matches a valve by vendor keys (flow, irrigation); Solite's relay gives `on_off_state`.
  water_valve: ["on_off_state"],
  // Sowel's list: the main meter is matched by its energy alone (an appliance has no entry:
  // any device fits it).
  energy_meter: ["energy", "power"],
  main_energy_meter: ["energy"],
  energy_production_meter: ["energy", "power"],
  sensor: [
    "temperature",
    "humidity",
    "pressure",
    "luminosity",
    "co2",
    "voc",
    "noise",
    "motion",
    "contact_door",
    "contact_window",
    "water_leak",
    "smoke",
  ],
  button: ["action"],
  // The awning, door, pool pump and pool cover are candidate-based here (`isCompatible`); the gate
  // is candidate-based in Sowel (spec 150), with no entry.
  // Sowel matches a thermostat by its contract (spec 177 in Sowel): see `isCompatible`.
  thermostat: ["setpoint"],
};

export const TYPE_ICONS: Partial<Record<EquipmentType, React.ReactNode>> = {
  light_onoff: <Lightbulb size={18} strokeWidth={1.5} />,
  light_dimmable: <SunDim size={18} strokeWidth={1.5} />,
  light_color: <Palette size={18} strokeWidth={1.5} />,
  shutter: <Blinds size={18} strokeWidth={1.5} />,
  switch: <ToggleLeft size={18} strokeWidth={1.5} />,
  sensor: <Gauge size={18} strokeWidth={1.5} />,
  button: <CircleDot size={18} strokeWidth={1.5} />,
  thermostat: <Thermometer size={18} strokeWidth={1.5} />,
  heater: <Heater size={18} strokeWidth={1.5} />,
  water_heater: <Droplets size={18} strokeWidth={1.5} />,
  water_valve: <WaterValveIcon size={18} strokeWidth={1.5} />,
  energy_meter: <Zap size={18} strokeWidth={1.5} />,
  main_energy_meter: <Zap size={18} strokeWidth={1.5} />,
  energy_production_meter: <Zap size={18} strokeWidth={1.5} />,
  appliance: <WashingMachine size={18} strokeWidth={1.5} />,
  awning: <AwningIcon size={18} strokeWidth={1.5} />,
  door: <DoorClosed size={18} strokeWidth={1.5} />,
  gate: <DoorOpen size={18} strokeWidth={1.5} />,
  pool_pump: <Waves size={18} strokeWidth={1.5} />,
  pool_cover: <Blinds size={18} strokeWidth={1.5} />,
  vmc: <Fan size={18} strokeWidth={1.5} />,
};

export const TYPE_LABELS: Partial<Record<EquipmentType, string>> = Object.fromEntries(
  SOLITE_EQUIPMENT_TYPES.map((type) => [type, `equipments.type.${type}`]),
);

/**
 * Whether a device fits an equipment type, as Sowel's `DeviceSelector` decides it for the twenty-one
 * types the form offers (specs 019, 084 and 091): lights, switches and shutters by their binding candidates, a thermostat by its
 * contract (a `setpoint` data or a `set_setpoint` order), a sensor, a button, a water heater, a
 * heater, a water valve or an energy meter by a data of the type's categories, an appliance by any
 * device.
 */
export function isCompatible(type: EquipmentType, device: DeviceWithData): boolean {
  const data = device.data ?? [];
  const orders = device.orders ?? [];
  if (CANDIDATE_BASED_TYPES.has(type))
    return computeBindingCandidates(type, data, orders).length > 0;
  if (type === "thermostat") return isThermostatDevice(data, orders);
  const categories = EQUIPMENT_TYPE_CATEGORIES[type];
  if (!categories || categories.length === 0) return true;
  return data.some((d) => categories.includes(d.category));
}
