// Ported from Sowel ui/src/components/dashboard/mobile-click-action.ts (commit e706a146). Cuts: the
// guarded gate (its `confirm` gesture and the multi-action gate), the weather and the forecast: the
// box has none of those. Spec 091: a gate with one boolean command acts on a tap (`now`). The water heater, the water valve and the heater (spec 084) tap
// through their presentation's toggle. Kept: the sheet for the
// dimmable lights, the shutter, the thermostat and the sensor; the direct toggle for the on/off
// light and the switch.
import type { TFunction } from "i18next";
import type { DashboardWidget, EquipmentWithDetails } from "../../types";
import { relayStateBinding } from "../../lib/binding-lookup";
import { lightRelay, sendAll, switchSends } from "../../lib/light-modules";
import { needsDetailSheet } from "./widget-utils";
import { gateCommandOf } from "./gate-state";
import { hasData } from "./offline-tile";
import { findToggleBinding, toggleValues } from "./presentation/resolve-helpers";
import { resolveWidgetPresentation } from "./presentation/resolveWidgetPresentation";

/**
 * What a tap on a mobile tile does (spec 196, pr8-geste). The tile draws it as
 * a corner glyph so a direct toggle never looks like a tile that opens a sheet:
 * - `toggle`: flips an on/off equipment on the spot;
 * - `now`: actuates at once, no state to flip;
 * - `sheet`: opens the detail sheet.
 */
export type MobileTapKind = "toggle" | "now" | "sheet";

export interface MobileClickAction {
  kind: MobileTapKind;
  run: () => void;
}

/** The corner glyph each gesture is drawn with. */
export type TapGlyphName = "power" | "chevron";

export function tapGlyphOf(kind: MobileTapKind): TapGlyphName {
  return kind === "sheet" ? "chevron" : "power";
}

function sheet(onOpenDetail: (() => void) | undefined): MobileClickAction | undefined {
  // A tile must not advertise a tap that leads nowhere.
  return onOpenDetail ? { kind: "sheet", run: onOpenDetail } : undefined;
}

/**
 * Determine the click action for a mobile equipment widget card:
 * detail sheet for complex types, direct toggle for simple on/off ones, nothing
 * otherwise. A disabled equipment never actuates on a tap (spec 196).
 */
export function getMobileClickAction(
  widget: DashboardWidget,
  equipment: EquipmentWithDetails,
  t: TFunction,
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>,
  onOpenDetail?: () => void,
): MobileClickAction | undefined {
  const type = equipment.type;

  // Offline: no order from a tap; the sheet, for the types that have one, says so.
  if (equipment.status === "offline" && hasData(equipment)) {
    return needsDetailSheet(type) || type === "sensor" ? sheet(onOpenDetail) : undefined;
  }

  // Complex widgets: open the detail sheet
  if (needsDetailSheet(type)) return sheet(onOpenDetail);

  // Spec 149: migrated types (the switch): the direct-tap toggle comes from the presentation
  // descriptor, the same source the desktop button uses, so the alias/value semantics can no
  // longer drift between the two surfaces.
  const presentation = resolveWidgetPresentation(widget, equipment, t);
  if (presentation) {
    const toggle = presentation.controls.find((c) => c.kind === "toggle");
    if (!toggle || !equipment.enabled) return undefined;
    return {
      kind: "toggle",
      run: () => {
        void onExecuteOrder(
          equipment.id,
          toggle.alias,
          toggle.on ? toggle.offValue : toggle.onValue,
        );
      },
    };
  }

  // Simple on/off (light_onoff): direct toggle
  if (type === "light_onoff") {
    // Spec 196: the desktop tile already refuses a disabled light; the phone
    // used to toggle it anyway.
    if (!equipment.enabled) return undefined;
    // The order and the value of the desktop tile.
    const toggle = findToggleBinding(equipment.orderBindings);
    if (toggle) {
      const dataBinding = relayStateBinding(equipment.dataBindings);
      const isOn = lightRelay(equipment, dataBinding?.value) === true;
      return {
        kind: "toggle",
        run: () => {
          const { onValue, offValue } = toggleValues(toggle);
          const value = isOn ? offValue : onValue;
          void sendAll(
            switchSends(equipment, { alias: toggle.alias, value }, !isOn),
            (alias, sent) => onExecuteOrder(equipment.id, alias, sent),
          );
        },
      };
    }
  }

  // Gate: one boolean command is a direct press (no value: an impulse); a disabled gate, or one
  // with no such command, does nothing on a tap.
  if (type === "gate") {
    const command = gateCommandOf(equipment);
    if (!command) return undefined;
    return { kind: "now", run: () => void onExecuteOrder(equipment.id, command.alias, null) };
  }

  // Sensor: open the detail sheet to see all data.
  if (type === "sensor") return sheet(onOpenDetail);

  return undefined;
}
