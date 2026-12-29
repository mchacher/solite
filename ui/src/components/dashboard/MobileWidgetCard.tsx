// Ported from Sowel ui/src/components/dashboard/MobileWidgetCard.tsx (commit e706a146), the classes
// and the layout unchanged. Cuts (spec 075): every type but the light, the shutter, the
// thermostat, the sensor and the switch (through the presentation descriptor); the order outcome
// line (spec 188), the forecast footer. The button is a sensor, as in Sowel. Spec 091 adds the
// awning, the door, the gate and the pool cover (the pool pump, the meters and the appliance go
// through the descriptor). Spec 094 adds the ventilation (a fan and its speed).
import { useTranslation } from "react-i18next";
import { Fan } from "lucide-react";
import type { TFunction } from "i18next";
import type { DashboardWidget, EquipmentWithDetails } from "../../types";
import { useEquipmentState } from "../equipments/useEquipmentState";
import { vmcSpeedOf } from "../equipments/vmcSpeed";
import {
  getSensorBindings,
  formatSensorValue,
  formatBooleanSensor,
  isBooleanSensorCategory,
} from "../equipments/sensorUtils";
import {
  LightBulbIcon,
  ShutterWidgetIcon,
  AwningWidgetIcon,
  GarageDoorIcon,
  GateWidgetIcon,
  SlidingGateIcon,
  PoolCoverIcon,
  ThermometerIcon,
  MultiSensorIcon,
} from "./WidgetIcons";
import { doorWordPill } from "../equipments/door-pill";
import { gateStateOf } from "./gate-state";
import { resolveWidgetPresentation } from "./presentation/resolveWidgetPresentation";
import { renderWidgetStateIcon, shutterLevel } from "./widget-icons";
import { EMPTY, formatPercent } from "../../lib/format";
import { brightnessPercent, brightnessScale } from "../../lib/brightness";
import { brightnessBinding, brightnessOrder, positionBinding } from "../../lib/binding-lookup";
import {
  resolveSetpoint,
  setpointLevel,
  setpointOwnerIsOff,
  setpointStateLine,
} from "../equipments/setpoint";
import type { MobileTapKind } from "./mobile-click-action";
import { TapGlyph } from "./TapGlyph";
import { CardModePills } from "./CardModePills";
import { EquipmentStatusBadge } from "../equipments/EquipmentStatusBadge";
import { OfflineIcon } from "./OfflineTile";
import { hasData, OFFLINE_CARD, OFFLINE_TEXT } from "./offline-tile";

interface MobileWidgetCardProps {
  widget: DashboardWidget;
  equipment: EquipmentWithDetails;
  /** Zone qualifier (spec 139), set only when a homonym shares the dashboard. */
  equipmentZone?: string;
  onClick?: () => void;
  /** What `onClick` does, drawn as the corner glyph (spec 196). */
  tapKind?: MobileTapKind;
  editMode?: boolean;
}

export function MobileWidgetCard({
  widget,
  equipment,
  equipmentZone,
  onClick,
  tapKind,
  editMode,
}: MobileWidgetCardProps) {
  const { t } = useTranslation();
  const label = widget.label || equipment.name;
  // Two half-width columns on a phone: joining the zone to the title would cut
  // it off exactly where it starts to disambiguate. Own line, quieter.
  const zone = widget.label ? undefined : equipmentZone;
  const live = useMobileState(widget, equipment, t);
  // Sowel's #1578: offline, the icon at rest and the badge, no last value.
  const offline = equipment.status === "offline" && hasData(equipment);
  const { icon, stateLines } = offline
    ? { icon: <OfflineIcon equipment={equipment} iconKey={widget.icon} />, stateLines: [] }
    : live;
  // Spec 196: the corner says what a tap does; a tile that does nothing is a
  // plain block that does not press, and edit mode shows no gesture.
  const gesture = !editMode && onClick ? tapKind : undefined;
  const className = `card relative p-2 flex flex-col items-center h-[120px] overflow-hidden w-full text-left ${
    onClick ? "cursor-pointer active:scale-[0.98] transition-transform" : ""
  } ${offline ? OFFLINE_CARD : ""}`;
  const body = (
    <>
      {gesture && <TapGlyph kind={gesture} />}

      {/* Label and zone. Spec 201: the mode of the recipe driving this
          equipment sits just under them, on the left. */}
      <div className="relative w-full flex flex-col items-center">
        <span
          className={`text-caption font-semibold text-text truncate w-full text-center ${
            editMode ? "pl-5 pr-8" : gesture ? "px-4" : ""
          } ${offline ? OFFLINE_TEXT : ""}`}
        >
          {label}
        </span>
        {zone && (
          <span className="text-micro text-text-tertiary truncate w-full text-center leading-tight">
            {zone}
          </span>
        )}
        <CardModePills equipmentId={equipment.id} size="sm" />
      </div>

      {/* Icon */}
      <div className="flex-1 flex items-center justify-center min-h-0">
        <div className="scale-50 origin-center">{icon}</div>
      </div>

      {/* State summary */}
      {stateLines.length > 0 && (
        <span className="text-micro text-text-secondary truncate max-w-full">
          {joinStateLines(stateLines)}
        </span>
      )}

      {offline && (
        <EquipmentStatusBadge
          status="offline"
          reason={equipment.statusReason}
          className={OFFLINE_TEXT}
        />
      )}

      {/* The name is the tile's text (title, zone, state); the gesture the
          corner glyph draws is said after it. */}
      {gesture && <span className="sr-only">{`, ${t(`dashboard.tap.${gesture}`)}`}</span>}
    </>
  );

  return onClick ? (
    <button type="button" onClick={onClick} className={className}>
      {body}
    </button>
  ) : (
    <div className={className}>{body}</div>
  );
}

/**
 * The state lines, one after the other. The empty marker and the separator are
 * the same en dash (#1343), so a missing value is dropped once something else
 * is said: « 12,3 kWh – – 5 min » would read as a typo.
 */
function joinStateLines(lines: string[]): string {
  const said = lines.length > 1 ? lines.filter((l) => l !== EMPTY) : lines;
  return said.join(" – ");
}

function useMobileState(
  widget: DashboardWidget,
  equipment: EquipmentWithDetails,
  t: TFunction,
): { icon: React.ReactNode; stateLines: string[] } {
  const {
    isLight,
    isShutter,
    isAwning,
    isDoor,
    isGate,
    isPoolCover,
    shutterIsOpen,
    isThermostat,
    isOn,
    relay,
  } = useEquipmentState(equipment);

  // Spec 149: migrated types (the switch) read the presentation descriptor; a null
  // descriptor falls through to the per-type branches below.
  const presentation = resolveWidgetPresentation(widget, equipment, t);
  if (presentation) {
    return {
      icon: presentation.icon({ surface: "mobile-card" }),
      stateLines: [presentation.state.primary, ...(presentation.state.secondary ?? [])],
    };
  }

  if (isLight) {
    const brightness = brightnessBinding(equipment.dataBindings);
    // Issue #933: the dimmer's declared range; Zigbee's only when none is declared.
    const scale = brightnessScale(brightnessOrder(equipment.orderBindings));
    const pct =
      brightness && typeof brightness.value === "number"
        ? brightnessPercent(brightness.value, scale)
        : null;
    const isDimmable = equipment.type === "light_dimmable" || equipment.type === "light_color";
    return {
      icon: renderWidgetStateIcon(widget.icon, <LightBulbIcon on={isOn} />),
      stateLines: [
        isDimmable && pct !== null
          ? formatPercent(pct)
          : relay === null
            ? EMPTY
            : isOn
              ? t("controls.on")
              : t("controls.off"),
      ],
    };
  }

  if (isShutter) {
    const pos = positionBinding(equipment.dataBindings);
    const position = pos && typeof pos.value === "number" ? pos.value : null;
    const level = position !== null ? shutterLevel(position) : null;
    const text =
      position === 100
        ? t("controls.opened")
        : position === 0
          ? t("controls.closed")
          : position !== null
            ? formatPercent(position)
            : null;
    return {
      icon: renderWidgetStateIcon(widget.icon, <ShutterWidgetIcon level={level} />),
      stateLines: text ? [text] : [],
    };
  }

  if (isAwning) {
    const pos = positionBinding(equipment.dataBindings);
    const position = pos && typeof pos.value === "number" ? pos.value : null;
    const text =
      position === 100
        ? t("controls.deployed")
        : position === 0
          ? t("controls.retracted")
          : position !== null
            ? formatPercent(position)
            : null;
    return {
      icon: renderWidgetStateIcon(
        widget.icon,
        <AwningWidgetIcon deployed={position !== null && position > 0} />,
      ),
      stateLines: text ? [text] : [],
    };
  }

  // The door's own word first, then its position (Sowel's spec 190).
  if (isDoor) {
    const pill = doorWordPill(equipment);
    const pos = positionBinding(equipment.dataBindings);
    const position = pos && typeof pos.value === "number" ? pos.value : null;
    const text = pill
      ? t(pill.key)
      : position === 100
        ? t("controls.doorOpen")
        : position === 0
          ? t("controls.doorClosed")
          : position !== null
            ? formatPercent(position)
            : null;
    return {
      icon: renderWidgetStateIcon(widget.icon, <GarageDoorIcon open={shutterIsOpen} />),
      stateLines: text ? [text] : [],
    };
  }

  if (equipment.type === "vmc") {
    const speed = vmcSpeedOf(equipment);
    const running = speed === "v1" || speed === "v2";
    const label =
      speed === "v2"
        ? t("equipments.vmc.v2")
        : speed === "v1"
          ? t("equipments.vmc.v1")
          : t("equipments.vmc.off");
    return {
      icon: renderWidgetStateIcon(
        widget.icon,
        <Fan
          size={96}
          strokeWidth={1.2}
          className={running ? "text-primary" : "text-text-tertiary"}
        />,
      ),
      stateLines: [label],
    };
  }

  if (isGate) {
    // By category, as the tile: a gate bound under another alias reads `unknown`.
    const gateState = gateStateOf(equipment);
    const GateIcon =
      widget.icon === "sliding_gate"
        ? SlidingGateIcon
        : widget.icon === "garage_door"
          ? GarageDoorIcon
          : GateWidgetIcon;
    return {
      icon: <GateIcon open={gateState === "open"} />,
      stateLines: [t(`controls.gate.${gateState}`)],
    };
  }

  if (isPoolCover) {
    const pos = positionBinding(equipment.dataBindings);
    const position = pos && typeof pos.value === "number" ? pos.value : null;
    const text =
      position === 100
        ? t("controls.opened")
        : position === 0
          ? t("controls.closed")
          : position !== null
            ? formatPercent(position)
            : null;
    return {
      icon: renderWidgetStateIcon(widget.icon, <PoolCoverIcon position={position} />),
      stateLines: text ? [text] : [],
    };
  }

  if (isThermostat) {
    const temp = equipment.dataBindings.find((b) => b.alias === "temperature");
    const tempVal = typeof temp?.value === "number" ? temp.value : null;
    // Spec 196, slice 8a: the card shows the setpoint too, "21,0° → 20,0°",
    // or "21,0° – arrêt" when the thermostat is off.
    const sp = resolveSetpoint(equipment);
    const level = setpointLevel(sp.value, sp.min, sp.max);
    return {
      icon: renderWidgetStateIcon(widget.icon, <ThermometerIcon warm={isOn} level={level} />),
      // "→ 20,0°" when the setpoint is known before the temperature.
      stateLines:
        tempVal !== null || sp.value !== null
          ? [setpointStateLine(tempVal, sp.value, setpointOwnerIsOff(equipment), t("controls.off"))]
          : [],
    };
  }

  if (equipment.type === "sensor" || equipment.type === "button") {
    const sensorIcon = renderWidgetStateIcon(widget.icon, <MultiSensorIcon />);
    const allSensorBindings = getSensorBindings(equipment.dataBindings);
    const visibleBindings = widget.config?.visibleBindings;
    const sensorBindings =
      visibleBindings && visibleBindings.length > 0
        ? visibleBindings
            .map((alias) => allSensorBindings.find((b) => b.alias === alias))
            .filter((b): b is (typeof allSensorBindings)[number] => !!b)
        : allSensorBindings;
    const lines: string[] = [];
    for (const b of sensorBindings.slice(0, 2)) {
      // A boolean sensor with no reading keeps its line, as a dash.
      if (isBooleanSensorCategory(b.category) || (b.value !== null && b.value !== undefined)) {
        // Category-driven like the desktop SensorValues (#315, #325): a
        // boolean-category value goes through the category-aware formatter
        // whatever its runtime type, so a string "ON"/"OFF" contact renders
        // the same localized label as a real boolean instead of raw text.
        lines.push(
          isBooleanSensorCategory(b.category)
            ? formatBooleanSensor(b.category, b.value, t)
            : formatSensorValue(b.value, b.unit ?? undefined, t),
        );
      }
    }
    return { icon: sensorIcon, stateLines: lines };
  }

  return { icon: null, stateLines: [] };
}
