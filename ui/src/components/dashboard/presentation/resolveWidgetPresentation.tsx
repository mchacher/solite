// Ported from Sowel ui/src/components/dashboard/presentation/resolveWidgetPresentation.tsx (commit
// e706a146). Cuts: the media player and the pool pump (the box serves neither); the switch is the
// one migrated type left.
import { createElement } from "react";
import type { TFunction } from "i18next";
import type { DashboardWidget, EquipmentWithDetails } from "../../../types";
import { CUSTOM_ICON_REGISTRY, customIconProps } from "../widget-icons";
import { PlugWidgetIcon } from "../WidgetIcons";
import type { WidgetControl, WidgetPresentation } from "./types";
import { findToggleBinding, isOnFromStateBinding, toggleValues } from "./resolve-helpers";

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

function resolveSwitch(equipment: EquipmentWithDetails, t: TFunction): WidgetPresentation {
  const on = isOnFromStateBinding(equipment);
  return {
    icon: () => <PlugWidgetIcon on={on} />,
    isActive: on,
    state: { primary: on ? t("controls.on") : t("controls.off") },
    controls: toggleControlOf(equipment, on, ["light_toggle", "toggle_power"]),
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
  const byType = equipment.type === "switch" ? resolveSwitch(equipment, t) : null;
  return byType && withCustomIcon(widget, byType);
}
