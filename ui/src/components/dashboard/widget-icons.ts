// Ported from Sowel ui/src/components/dashboard/widget-icons.ts (commit e706a146). Cuts: the
// registry entries of drawings the box does not serve (heater, water heater, water
// leak, smoke, CO2, pressure, water valve, air compressor, 3D printer: the tile of the
// heater, the water heater and the water valve takes its drawing from `WidgetIcons`, spec 084; spec
// 091 brings back the awning, the three gate drawings and the two pool ones), the Lucide icons
// and categories of those families, and the equipment types and families the box does not serve
// in the default icon tables.
import { createElement, type ComponentType, type ReactElement } from "react";
import {
  Lightbulb,
  LampDesk,
  LampFloor,
  Lamp,
  Sun,
  Sparkles,
  SunDim,
  DoorOpen,
  DoorClosed,
  ArrowUpDown,
  Thermometer,
  Flame,
  Snowflake,
  Fan,
  Wind,
  Droplets,
  Gauge,
  Activity,
  Zap,
  Power,
  Battery,
  Signal,
  Home,
  Sofa,
  Bed,
  CookingPot,
  Bath,
  Car,
  Trees,
  Flower2,
  Star,
  Heart,
  CircleDot,
  ToggleLeft,
  Settings,
  Radio,
  type LucideIcon,
} from "lucide-react";
import type { EquipmentType, WidgetFamily } from "../../types";
import {
  LightBulbIcon,
  ShutterWidgetIcon,
  AwningWidgetIcon,
  GateWidgetIcon,
  SlidingGateIcon,
  GarageDoorIcon,
  PoolPumpIcon,
  PoolCoverIcon,
  ThermometerIcon,
  MultiSensorIcon,
  HumiditySensorIcon,
  LuminositySensorIcon,
  PlugWidgetIcon,
  MotionSensorIcon,
  ContactSensorIcon,
} from "./WidgetIcons";

// ============================================================
// Utility: shutter level bucket (moved from WidgetIcons.tsx to avoid react-refresh lint)
// ============================================================

/** Returns a shutter level bucket: 0, 25, 50, 75, or 100 */
export function shutterLevel(position: number): number {
  if (position <= 12) return 0;
  if (position <= 37) return 25;
  if (position <= 62) return 50;
  if (position <= 87) return 75;
  return 100;
}

// ============================================================
// Custom SVG icon registry: rich icons with state
// ============================================================

/**
 * The props a drawing is rendered from: whatever state the equipment's own
 * icon is given (`{ on }`, `{ open }`, `{ position }`...). Deliberately open:
 * each equipment type owns its vocabulary, the registry only adapts it.
 */
export type IconStateProps = Record<string, unknown>;

export interface CustomIconEntry {
  label: string;
  component: ComponentType<IconStateProps>;
  /**
   * Frozen props for the ICON PICKER's thumbnail, and nothing else. A live
   * tile renders the drawing from the equipment's real state.
   */
  previewProps: IconStateProps;
  /** Adapt the live state to this drawing's own vocabulary (none of the box's drawings needs it). */
  fromState?: (state: IconStateProps) => IconStateProps;
  /** Categories this icon applies to (for filtering in picker) */
  types: string[];
}

export const CUSTOM_ICON_REGISTRY: Record<string, CustomIconEntry> = {
  light_bulb: {
    label: "Ampoule",
    component: LightBulbIcon as ComponentType<Record<string, unknown>>,
    previewProps: { on: true },
    types: ["light_onoff", "light_dimmable", "light_color", "lights"],
  },
  shutter: {
    label: "Volet",
    component: ShutterWidgetIcon as ComponentType<Record<string, unknown>>,
    previewProps: { level: 2 },
    types: ["shutter", "shutters"],
  },
  awning: {
    label: "Store banne",
    component: AwningWidgetIcon as ComponentType<Record<string, unknown>>,
    previewProps: { deployed: true },
    types: ["awning", "awnings"],
  },
  gate: {
    label: "Portail battant",
    component: GateWidgetIcon as ComponentType<Record<string, unknown>>,
    previewProps: { open: false },
    types: ["gate", "door"],
  },
  sliding_gate: {
    label: "Portail coulissant",
    component: SlidingGateIcon as ComponentType<Record<string, unknown>>,
    previewProps: { open: false },
    types: ["gate", "door"],
  },
  garage_door: {
    label: "Porte de garage",
    component: GarageDoorIcon as ComponentType<Record<string, unknown>>,
    previewProps: { open: false },
    types: ["gate", "door"],
  },
  pool_pump: {
    label: "Pompe piscine",
    component: PoolPumpIcon as ComponentType<Record<string, unknown>>,
    previewProps: { on: false },
    types: ["pool_pump", "pool"],
  },
  pool_cover: {
    label: "Volet piscine",
    component: PoolCoverIcon as ComponentType<Record<string, unknown>>,
    previewProps: { position: 50 },
    types: ["pool_cover", "pool"],
  },
  thermometer: {
    label: "Thermomètre",
    component: ThermometerIcon as ComponentType<Record<string, unknown>>,
    previewProps: { warm: true, level: 0.5 },
    types: ["thermostat", "heating"],
  },
  multi_sensor: {
    label: "Capteur multi",
    component: MultiSensorIcon as ComponentType<Record<string, unknown>>,
    previewProps: {},
    types: ["sensor", "sensors"],
  },
  humidity_sensor: {
    label: "Humidité",
    component: HumiditySensorIcon as ComponentType<Record<string, unknown>>,
    previewProps: {},
    types: ["sensor", "sensors"],
  },
  luminosity_sensor: {
    label: "Luminosité",
    component: LuminositySensorIcon as ComponentType<Record<string, unknown>>,
    previewProps: {},
    types: ["sensor", "sensors"],
  },
  plug: {
    label: "Prise",
    component: PlugWidgetIcon as ComponentType<Record<string, unknown>>,
    previewProps: { on: true },
    types: ["switch"],
  },
  motion_sensor: {
    label: "Mouvement",
    component: MotionSensorIcon as ComponentType<Record<string, unknown>>,
    previewProps: { active: true },
    types: ["sensor", "sensors"],
  },
  contact_sensor: {
    label: "Ouverture",
    component: ContactSensorIcon as ComponentType<Record<string, unknown>>,
    previewProps: { open: false },
    types: ["sensor", "sensors"],
  },
};

// ============================================================
// Lucide icon map (simple icons for fallback / general use)
// ============================================================

export const ICON_MAP: Record<string, LucideIcon> = {
  Lightbulb,
  LampDesk,
  LampFloor,
  Lamp,
  Sun,
  Sparkles,
  SunDim,
  DoorOpen,
  DoorClosed,
  ArrowUpDown,
  Thermometer,
  Flame,
  Snowflake,
  Fan,
  Wind,
  Droplets,
  Gauge,
  Activity,
  Zap,
  Power,
  Battery,
  Signal,
  Home,
  Sofa,
  Bed,
  CookingPot,
  Bath,
  Car,
  Trees,
  Flower2,
  Star,
  Heart,
  CircleDot,
  ToggleLeft,
  Settings,
  Radio,
};

const EQUIPMENT_DEFAULT_ICONS: Partial<Record<EquipmentType, string>> = {
  light_onoff: "Lightbulb",
  light_dimmable: "Lightbulb",
  light_color: "Lightbulb",
  shutter: "ArrowUpDown",
  awning: "ArrowUpDown",
  sensor: "Thermometer",
  thermostat: "Thermometer",
  gate: "DoorOpen",
  door: "DoorOpen",
  switch: "ToggleLeft",
  button: "CircleDot",
  pool_pump: "Droplets",
  pool_cover: "ArrowUpDown",
  vmc: "Fan",
};

const FAMILY_DEFAULT_ICONS: Record<WidgetFamily, string> = {
  lights: "Lightbulb",
  shutters: "ArrowUpDown",
  heating: "Flame",
  sensors: "Gauge",
};

export function getWidgetIcon(
  iconName: string | undefined,
  equipmentTypeOrFamily: EquipmentType | WidgetFamily,
): LucideIcon {
  if (iconName && ICON_MAP[iconName]) {
    return ICON_MAP[iconName];
  }
  // Try equipment type default
  const eqDefault = EQUIPMENT_DEFAULT_ICONS[equipmentTypeOrFamily as EquipmentType];
  if (eqDefault && ICON_MAP[eqDefault]) return ICON_MAP[eqDefault];
  // Try family default
  const famDefault = FAMILY_DEFAULT_ICONS[equipmentTypeOrFamily as WidgetFamily];
  if (famDefault && ICON_MAP[famDefault]) return ICON_MAP[famDefault];
  // Fallback
  return Home;
}

export function renderWidgetIcon(
  iconName: string | undefined,
  equipmentTypeOrFamily: EquipmentType | WidgetFamily,
  props: { size: number; strokeWidth: number },
) {
  const Icon = getWidgetIcon(iconName, equipmentTypeOrFamily);
  return createElement(Icon, props);
}

/**
 * Boolean props the drawings use for "this appliance is doing something".
 * A custom icon can be picked for any equipment (the picker offers every
 * drawing under "other"), so whichever one its type computed fills in the
 * ones this particular drawing reads. Numeric state (`level`, `position`)
 * is NOT cross-filled: those value spaces differ per family.
 */
const ACTIVITY_PROPS = ["on", "open", "active", "deployed", "warm", "comfort"] as const;

/** Props to render a custom drawing with, from the state its widget resolved. */
export function customIconProps(entry: CustomIconEntry, state: IconStateProps): IconStateProps {
  const filled: IconStateProps = { ...state };
  const source = ACTIVITY_PROPS.find((key) => state[key] !== undefined);
  if (source !== undefined) {
    const active = Boolean(state[source]);
    for (const key of ACTIVITY_PROPS) {
      if (filled[key] === undefined) filled[key] = active;
    }
  }
  return entry.fromState ? entry.fromState(filled) : filled;
}

/**
 * Render a dashboard widget's icon: the hand-picked drawing when the widget
 * has one (#318), else the type's own element unchanged. The custom drawing
 * inherits the very props the type icon was built with, so both follow the
 * equipment's state: there is no second rule to keep in sync.
 */
export function renderWidgetStateIcon(
  iconKey: string | undefined,
  typeIcon: ReactElement,
): ReactElement {
  const entry = iconKey ? CUSTOM_ICON_REGISTRY[iconKey] : undefined;
  if (!entry) return typeIcon;
  return createElement(entry.component, customIconProps(entry, typeIcon.props as IconStateProps));
}
