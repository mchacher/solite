// Ported from Sowel ui/src/components/dashboard/WidgetGrid.tsx (commit e706a146): the edit mode,
// `DndContext`, `SortableWidget` and `PickerOverlay`, with their classes and their `@dnd-kit`
// setup (pointer 8 px, touch 300 ms, keyboard). Spec 075: this file is the lazy chunk of the edit
// mode, loaded when the administrator presses Edit (dnd-kit never reaches the first load). Cuts:
// the recipe, timed and guarded-gate tiles; the bindings picker is offered for the sensor and the
// button (Sowel's also lists the weather station).
import { useCallback, useState, useRef, useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import {
  DndContext,
  closestCenter,
  PointerSensor,
  TouchSensor,
  KeyboardSensor,
  useSensor,
  useSensors,
  type DragEndEvent,
} from "@dnd-kit/core";
import { SortableContext, rectSortingStrategy, useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { GripVertical, X, Palette, SlidersHorizontal } from "lucide-react";
import type { DashboardWidget, EquipmentWithDetails, ZoneWithChildren } from "../../types";
import { IconPicker } from "./IconPicker";
import { BindingsPicker } from "./BindingsPicker";
import { WidgetRenderer } from "./WidgetRenderer";
import { useDashboard } from "../../store/useDashboard";
import { getSensorBindings } from "../equipments/sensorUtils";
import { EQUIPMENT_ZONE_SEPARATOR } from "../../lib/zone-path";

interface DashboardEditorProps {
  widgets: DashboardWidget[];
  equipmentMap: Map<string, EquipmentWithDetails>;
  zoneMap: Map<string, ZoneWithChildren>;
  zoneLabels: Map<string, string>;
  equipmentZones: Map<string, string>;
  equipments: EquipmentWithDetails[];
  isMobile: boolean;
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  onReorder: (order: string[]) => void;
  onDelete: (id: string) => void;
  /** Runs a write of the page and shows its refusal on the page's line (spec 075). */
  onWrite: (write: () => Promise<unknown>) => Promise<void>;
}

export function DashboardEditor({
  widgets,
  equipmentMap,
  zoneMap,
  zoneLabels,
  equipmentZones,
  equipments,
  isMobile,
  onExecuteOrder,
  onReorder,
  onDelete,
  onWrite,
}: DashboardEditorProps) {
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 8 } }),
    useSensor(TouchSensor, { activationConstraint: { delay: 300, tolerance: 8 } }),
    useSensor(KeyboardSensor),
  );

  const handleDragEnd = useCallback(
    (event: DragEndEvent) => {
      const { active, over } = event;
      if (!over || active.id === over.id) return;
      const oldIndex = widgets.findIndex((w) => w.id === active.id);
      const newIndex = widgets.findIndex((w) => w.id === over.id);
      if (oldIndex === -1 || newIndex === -1) return;
      const newOrder = [...widgets];
      const [moved] = newOrder.splice(oldIndex, 1);
      newOrder.splice(newIndex, 0, moved);
      onReorder(newOrder.map((w) => w.id));
    },
    [widgets, onReorder],
  );

  const ids = widgets.map((w) => w.id);

  return (
    <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={handleDragEnd}>
      <SortableContext items={ids} strategy={rectSortingStrategy}>
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-2 sm:gap-3">
          {widgets.map((widget) => (
            <SortableWidget
              key={widget.id}
              widget={widget}
              equipmentMap={equipmentMap}
              zoneMap={zoneMap}
              zoneLabels={zoneLabels}
              equipmentZones={equipmentZones}
              equipments={equipments}
              onExecuteOrder={onExecuteOrder}
              onDelete={onDelete}
              onWrite={onWrite}
              isMobile={isMobile}
            />
          ))}
        </div>
      </SortableContext>
    </DndContext>
  );
}

/** The card's two title lines as one string, for the rename field. */
function equipmentLabel(
  equipment: EquipmentWithDetails | undefined,
  zone: string | undefined,
): string | undefined {
  if (!equipment) return undefined;
  return zone ? `${equipment.name}${EQUIPMENT_ZONE_SEPARATOR}${zone}` : equipment.name;
}

function getEquipmentType(
  widget: DashboardWidget,
  equipmentMap: Map<string, EquipmentWithDetails>,
): string | undefined {
  if (widget.type === "equipment" && widget.equipmentId) {
    return equipmentMap.get(widget.equipmentId)?.type;
  }
  if (widget.type === "zone" && widget.family) {
    return widget.family;
  }
  return undefined;
}

/** Wrapper for the edit-mode popovers (icon + bindings pickers). On mobile the
 *  card carries the `animate-jiggle` transform, and a transformed ancestor
 *  becomes the containing block + stacking context for its `fixed` descendants
 *  which trapped the full-screen overlay behind sibling cards and shrank its
 *  backdrop to the card (#538). Portal the mobile overlay to <body> so it
 *  escapes; the desktop popover stays anchored under its trigger button. */
export function PickerOverlay({
  mobile,
  onDismiss,
  children,
}: {
  mobile: boolean;
  onDismiss: () => void;
  children: ReactNode;
}) {
  const overlay = (
    <div
      className={
        mobile
          ? "fixed inset-0 z-50 flex items-start justify-center pt-24"
          : "absolute top-7 left-0 right-0 z-20"
      }
    >
      {mobile && <div className="fixed inset-0 bg-black/20" onClick={onDismiss} />}
      {children}
    </div>
  );
  return mobile ? createPortal(overlay, document.body) : overlay;
}

function SortableWidget({
  widget,
  equipmentMap,
  zoneMap,
  zoneLabels,
  equipmentZones,
  equipments,
  onExecuteOrder,
  onDelete,
  onWrite,
  isMobile,
}: {
  widget: DashboardWidget;
  equipmentMap: Map<string, EquipmentWithDetails>;
  zoneMap: Map<string, ZoneWithChildren>;
  zoneLabels: Map<string, string>;
  equipmentZones: Map<string, string>;
  equipments: EquipmentWithDetails[];
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  onDelete: (id: string) => void;
  onWrite: (write: () => Promise<unknown>) => Promise<void>;
  isMobile: boolean;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id: widget.id,
  });
  const [showIconPicker, setShowIconPicker] = useState(false);
  const [showBindingsPicker, setShowBindingsPicker] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [renameValue, setRenameValue] = useState("");
  const renameRef = useRef<HTMLInputElement>(null);
  const { updateWidget } = useDashboard();

  useEffect(() => {
    if (renaming && renameRef.current) {
      renameRef.current.focus();
      renameRef.current.select();
    }
  }, [renaming]);

  const style: React.CSSProperties = {
    transform: CSS.Transform.toString(transform),
    transition,
    opacity: isDragging ? 0.6 : 1,
    ...(isDragging && isMobile
      ? { zIndex: 50, scale: "1.05", boxShadow: "0 8px 24px rgba(0,0,0,0.15)" }
      : {}),
  };

  const eqType = getEquipmentType(widget, equipmentMap);
  const isSensorWidget = eqType === "sensor" || eqType === "sensors" || eqType === "button";
  const sensorEquipment =
    isSensorWidget && widget.type === "equipment" && widget.equipmentId
      ? equipmentMap.get(widget.equipmentId)
      : undefined;
  const sensorBindings = sensorEquipment ? getSensorBindings(sensorEquipment.dataBindings) : [];

  // The rename field opens on everything the card is showing, zone line
  // included: a manual label replaces both, so dropping the zone here would
  // silently throw away the only thing separating this widget from its twin.
  const currentLabel =
    widget.label ||
    (widget.type === "equipment" && widget.equipmentId
      ? equipmentLabel(equipmentMap.get(widget.equipmentId), equipmentZones.get(widget.equipmentId))
      : undefined) ||
    (widget.type === "zone" && widget.zoneId ? zoneLabels.get(widget.zoneId) : undefined) ||
    "";

  const handleRenameStart = () => {
    setRenameValue(currentLabel);
    setRenaming(true);
  };

  const handleRenameCommit = () => {
    setRenaming(false);
    const trimmed = renameValue.trim();
    if (trimmed && trimmed !== currentLabel) {
      // A refusal (a bound, a full file) shows on the page's line; the label stays as it was.
      void onWrite(() => updateWidget(widget.id, { label: trimmed }));
    }
  };

  // Icon size for mobile vs desktop overlay buttons
  const iconSize = isMobile ? 12 : 14;
  // dnd-kit types its `role` as a plain string, Preact's attributes want an ARIA role.
  const dragProps = {
    ...attributes,
    ...listeners,
  } as unknown as React.HTMLAttributes<HTMLDivElement>;

  return (
    <div
      ref={setNodeRef}
      style={style}
      className={`relative ${isMobile && !isDragging ? "animate-jiggle" : ""}`}
      {...(isMobile ? dragProps : {})}
    >
      {/* Drag handle: on desktop: listeners here; on mobile: whole card is draggable */}
      <div
        {...(isMobile ? {} : dragProps)}
        className="absolute top-1 left-1 z-20 p-1 cursor-grab active:cursor-grabbing text-text-tertiary hover:text-text-secondary"
      >
        <GripVertical size={iconSize} strokeWidth={1.5} />
      </div>
      {/* Bindings config button (sensor widgets only) */}
      {isSensorWidget && sensorBindings.length > 0 && (
        <button
          onClick={() => setShowBindingsPicker(!showBindingsPicker)}
          className="absolute top-1 right-13 z-20 p-1 text-text-tertiary hover:text-primary transition-colors cursor-pointer"
        >
          <SlidersHorizontal size={iconSize} strokeWidth={1.5} />
        </button>
      )}
      {/* Icon picker button */}
      <button
        onClick={() => setShowIconPicker(!showIconPicker)}
        className="absolute top-1 right-7 z-20 p-1 text-text-tertiary hover:text-primary transition-colors cursor-pointer"
      >
        <Palette size={iconSize} strokeWidth={1.5} />
      </button>
      {/* Delete button */}
      <button
        onClick={() => onDelete(widget.id)}
        className="absolute top-1 right-1 z-20 p-1 text-text-tertiary hover:text-error transition-colors cursor-pointer"
      >
        <X size={iconSize} strokeWidth={1.5} />
      </button>
      {/* Rename overlay on title area */}
      {renaming ? (
        <div
          className={`absolute ${isMobile ? "top-[2px] left-6 right-6" : "top-[10px] left-3 right-3"} z-10`}
        >
          <input
            ref={renameRef}
            value={renameValue}
            onChange={(e) => setRenameValue(e.currentTarget.value)}
            onBlur={handleRenameCommit}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleRenameCommit();
              if (e.key === "Escape") setRenaming(false);
            }}
            className={`w-full font-semibold text-text text-center bg-surface border border-primary/40 rounded-sm px-1 py-0 outline-none focus:ring-1 focus:ring-primary/30 ${
              isMobile ? "text-micro" : "text-lead"
            }`}
          />
        </div>
      ) : (
        <button
          onClick={handleRenameStart}
          className={`absolute ${isMobile ? "top-[2px] left-6 right-6 h-[18px]" : "top-[10px] left-7 right-7 h-[24px]"} z-10 cursor-text rounded-sm hover:bg-primary/5 transition-colors`}
        />
      )}
      {/* Bindings picker popover */}
      {showBindingsPicker && sensorBindings.length > 0 && (
        <PickerOverlay mobile={isMobile} onDismiss={() => setShowBindingsPicker(false)}>
          <BindingsPicker
            bindings={sensorBindings}
            visibleAliases={widget.config?.visibleBindings}
            onUpdate={(aliases) => {
              void onWrite(() =>
                updateWidget(widget.id, {
                  config:
                    aliases.length > 0 ? { ...widget.config, visibleBindings: aliases } : null,
                }),
              );
            }}
            onClose={() => setShowBindingsPicker(false)}
            mobile={isMobile}
          />
        </PickerOverlay>
      )}
      {/* Icon picker popover */}
      {showIconPicker && (
        <PickerOverlay mobile={isMobile} onDismiss={() => setShowIconPicker(false)}>
          <IconPicker
            currentIcon={widget.icon}
            equipmentType={eqType}
            onSelect={(iconName) => {
              void onWrite(() => updateWidget(widget.id, { icon: iconName }));
            }}
            onClose={() => setShowIconPicker(false)}
            mobile={isMobile}
          />
        </PickerOverlay>
      )}
      <WidgetRenderer
        widget={widget}
        equipmentMap={equipmentMap}
        zoneMap={zoneMap}
        zoneLabels={zoneLabels}
        equipmentZones={equipmentZones}
        equipments={equipments}
        onExecuteOrder={onExecuteOrder}
        isMobile={isMobile}
        editMode={true}
      />
    </div>
  );
}
