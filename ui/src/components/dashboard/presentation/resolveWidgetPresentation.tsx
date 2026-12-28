// Ported from Sowel ui/src/components/dashboard/presentation/resolveWidgetPresentation.tsx (commit
// e706a146). Cuts: the media player (the box serves none). Spec 091 adds the pool pump (its relay's
// toggle and on / off; the daily runtime line is left out: nothing computes it). Spec 084 adds the
// water heater, the heater and the water valve, which Sowel draws in their own sub-widgets of
// `EquipmentWidget`: here the descriptor shows them as the row does (the water heater's water
// temperature and power, the heater's eco / comfort, the valve's open / closed) with the toggle
// as the only control (the water heater's day energy and the valve's flow and irrigation
// settings are left out). Spec 091 adds the three energy meters (the live power, or a dash and
// the age of a stale reading; never an energy figure) and the appliance (its state and power;
// the job phase, progress and remaining time are left out), with no control.
import { createElement } from "react";
import type { TFunction } from "i18next";
import { WashingMachine } from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails } from "../../../types";
import { CUSTOM_ICON_REGISTRY, customIconProps } from "../widget-icons";
import {
  EnergyMeterIcon,
  HeaterWidgetIcon,
  PlugWidgetIcon,
  PoolPumpIcon,
  WaterHeaterIcon,
  WaterValveWidgetIcon,
} from "../WidgetIcons";
import type { WidgetControl, WidgetPresentation } from "./types";
import { findToggleBinding, relayStateOf, toggleValues } from "./resolve-helpers";
import { heaterModeOrder, resolveHeaterState } from "../../../lib/heater-contract";
import { heaterModeKey } from "../../equipments/heaterMode";
import { EMPTY, formatPower, formatTemperature } from "../../../lib/format";
import { formatRelative } from "../../../lib/format-relative";
import { resolvePowerReading } from "../../../lib/power-reading";
import { pickLivePowerBinding } from "../../../lib/energy-meter-display";
import { applianceIsOn, applianceState, applianceStateLabelKey } from "../../../lib/appliance";

// Spec 149 (issue #325): single source of truth for a widget type's
// icon/state/controls. Returns null for types not migrated: callers fall
// back to their per-type path.
//
// Pure function on purpose (no hooks): it can be exercised by plain unit
// tests and called from non-component code (the mobile tap action).

/**
 * Custom widget icon (#318) wins over the type default on every surface,
 * and follows the same state the type default would have shown. It reads the
 * descriptor's own `isActive`, so there is one on/off rule per type and the
 * drawing can never disagree with the state pill beside it.
 */
function withCustomIcon(
  widget: DashboardWidget,
  presentation: WidgetPresentation,
): WidgetPresentation {
  const custom = widget.icon ? CUSTOM_ICON_REGISTRY[widget.icon] : undefined;
  if (!custom) return presentation;
  const props = customIconProps(custom, { on: presentation.isActive });
  return { ...presentation, icon: () => createElement(custom.component, props) };
}

/** Build the single toggle control, or none when no togglable order exists. */
function toggleControlOf(
  equipment: EquipmentWithDetails,
  on: boolean,
  categories: Parameters<typeof findToggleBinding>[1],
): WidgetControl[] {
  const binding = findToggleBinding(equipment.orderBindings, categories);
  if (!binding) return [];
  return [{ kind: "toggle", alias: binding.alias, on, ...toggleValues(binding) }];
}

/** On, Off, or the dash of a relay that never reported. */
function relayWord(relay: boolean | null, t: TFunction): string {
  if (relay === null) return EMPTY;
  return relay ? t("controls.on") : t("controls.off");
}

function resolveSwitch(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const relay = relayStateOf(equipment);
  const on = relay === true;
  return {
    icon: () => <PlugWidgetIcon on={on} />,
    isActive: on,
    state: { primary: relayWord(relay, t) },
    controls: toggleControlOf(equipment, on, ["light_toggle", "toggle_power"]),
  };
}

function resolvePoolPump(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const relay = relayStateOf(equipment);
  const on = relay === true;
  return {
    icon: () => <PoolPumpIcon on={on} />,
    isActive: on,
    state: { primary: relayWord(relay, t) },
    // Category-first, including `pool_pump_toggle`, so an unrelated boolean order on a multi-relay
    // pump cannot win over the real toggle.
    controls: toggleControlOf(equipment, on, ["pool_pump_toggle", "light_toggle", "toggle_power"]),
  };
}

function resolveWaterHeater(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const relay = relayStateOf(equipment);
  const on = relay === true;
  const secondary: string[] = [];
  const water = equipment.dataBindings.find((b) => b.alias === "water_temperature");
  if (typeof water?.value === "number") {
    secondary.push(formatTemperature(water.value, { style: "compact" }));
  }
  const power = resolvePowerReading(
    equipment,
    equipment.dataBindings.find((b) => b.category === "power"),
  );
  if (power.watts !== null) secondary.push(formatPower(power.watts));
  return {
    icon: () => <WaterHeaterIcon on={on} />,
    isActive: on,
    state: {
      primary: relayWord(relay, t),
      ...(secondary.length > 0 ? { secondary } : {}),
    },
    controls: toggleControlOf(equipment, on, ["light_toggle", "toggle_power"]),
  };
}

function resolveWaterValve(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const relay = relayStateOf(equipment);
  const open = relay === true;
  return {
    icon: () => <WaterValveWidgetIcon open={open} />,
    isActive: open,
    state: {
      primary: relay === null ? EMPTY : open ? t("controls.opened") : t("controls.closed"),
    },
    controls: toggleControlOf(equipment, open, ["valve_toggle", "light_toggle", "toggle_power"]),
  };
}

/**
 * An energy meter (spec 091): the live `power` binding only, never an energy (no surface of the
 * box reads `energy`). A stale or missing reading is a dash, with the age of the stale one.
 */
function resolveEnergyMeter(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const binding = pickLivePowerBinding(equipment.dataBindings);
  const reading = resolvePowerReading(equipment, binding);
  // The box's own `stale` flag withholds the figure too, as the age judged from the binding.
  const flagged = reading.verdict === "current" && binding?.stale === true;
  const watts = flagged ? null : reading.watts;
  const since = flagged ? (binding?.lastUpdated ?? null) : reading.since;
  return {
    icon: () => <EnergyMeterIcon />,
    isActive: false,
    state: {
      primary: watts !== null ? formatPower(watts) : EMPTY,
      ...(reading.verdict === "stale" || flagged ? { secondary: [formatRelative(since, t)] } : {}),
    },
    controls: [],
    accent: equipment.type === "energy_production_meter" ? "success" : null,
  };
}

/** The appliance (spec 091): on or off from its power, else from its state; its power beside. */
function resolveAppliance(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const on = applianceIsOn(equipment.dataBindings);
  const state = applianceState(equipment.dataBindings);
  const labelKey = state ? applianceStateLabelKey(state) : null;
  const power = resolvePowerReading(
    equipment,
    equipment.dataBindings.find((b) => b.alias === "power"),
  );
  return {
    icon: (ctx) => (
      <WashingMachine
        size={ctx.surface === "mobile-card" ? 96 : 72}
        strokeWidth={0.8}
        className={on ? "text-active" : "text-illu"}
      />
    ),
    isActive: on,
    state: {
      primary: !on
        ? t("controls.off")
        : state
          ? labelKey
            ? t(labelKey)
            : state
          : t("controls.on"),
      ...(power.watts !== null ? { secondary: [formatPower(power.watts)] } : {}),
    },
    controls: [],
  };
}

/**
 * A relay heater: ON is eco, OFF is comfort, no reading is unknown (Sowel's `HeaterEquipmentWidget`).
 * The toggle is "on" while the heater is in comfort, so a tap sends eco, and from an unknown state
 * a tap puts it in comfort.
 */
function resolveHeater(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const state = resolveHeaterState(equipment.dataBindings);
  const comfort = state.mode === "comfort";
  const toComfort = heaterModeOrder(equipment.orderBindings, "comfort");
  const toEco = heaterModeOrder(equipment.orderBindings, "eco");
  return {
    icon: () => <HeaterWidgetIcon comfort={comfort} />,
    isActive: comfort,
    state: { primary: t(heaterModeKey(state.mode)) },
    controls:
      toComfort && toEco
        ? [
            {
              kind: "toggle",
              alias: toComfort.alias,
              on: comfort,
              onValue: toComfort.value,
              offValue: toEco.value,
            },
          ]
        : [],
  };
}

/**
 * Resolve the presentation descriptor for a dashboard equipment widget.
 * Returns null when the equipment type has not been migrated: the caller
 * must then use its per-type rendering path.
 */
export function resolveWidgetPresentation(
  widget: DashboardWidget,
  equipment: EquipmentWithDetails,
  // Localizer for descriptor state text (on/off words; spec 196 2a).
  t: TFunction,
): WidgetPresentation | null {
  const byType = resolveByType(equipment, t);
  return byType && withCustomIcon(widget, byType);
}

function resolveByType(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation | null {
  switch (equipment.type) {
    case "switch":
      return resolveSwitch(equipment, t);
    case "pool_pump":
      return resolvePoolPump(equipment, t);
    case "water_heater":
      return resolveWaterHeater(equipment, t);
    case "water_valve":
      return resolveWaterValve(equipment, t);
    case "heater":
      return resolveHeater(equipment, t);
    case "energy_meter":
    case "main_energy_meter":
    case "energy_production_meter":
      return resolveEnergyMeter(equipment, t);
    case "appliance":
      return resolveAppliance(equipment, t);
    default:
      return null;
  }
}
