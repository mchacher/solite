// Ported from Sowel ui/src/pages/EquipmentDetailPage.tsx (Sowel commit 5da84dc1, UI 1.87.0), with
// its `DevicesSection` and `ChangeDeviceModal` (spec 030, R3 to R6, decision D50). Added: the 24 h
// sparkline of the recorded measures (spec 067), and the history panel under the Values card (spec 116:
// the aliases come from `GET /history/:id`). Cut: the panels of the other types (shutter, thermostat, gate, timed command,
// family, button actions...), the type change on edit, the order outcome line, the admin test and
// the router. The page takes the equipment from the store (`useEquipments`, live), not from its own
// read; the back link goes to the equipment's room (Sowel's fallback: Solite has no router state);
// the icon tile is the room row's. Changes: removing a binding shows a refusal for 5 s; a device
// name is a link to its page; the dialogs are on Solite's `Modal`; "Change devices" writes the
// creation form's plan and stops at the first refusal. Added: the Enabled row (`EnabledRow`).
// Spec 084: the water heater and the water valve take the light's on/off control, the heater its
// eco / comfort one (`HeaterControl`); the valve's irrigation settings and the water heater's day
// energy are left out. Spec 091: the appliance has its panel (`AppliancePanel`: state and power);
// the pool pump takes the
// light's on/off control, the gate its `GateControl` (state and one button), the awning, the door
// and the pool cover the shutter's control; the bindings list shows the gate's and the cover's
// virtual binding as served (without a remove button, and left out of the devices and of the
// bindings the "Change devices" dialog rewrites). Spec 094: the ventilation has its speed selector
// (`VmcControl`, Off / V1 / V2, segmented). Spec 096: the Energy card (Sowel's, spec 196 of Sowel):
// `EnergyDataPanel` (the box's four counters) and `ElectricalMeteringPanel`, on a main or production
// meter and on a submeter (`isSubmeterEquipment`); Sowel's `ev_charger` exception is left out (the
// box has no charger).
// The Edit button and the Configuration card (enabled, bindings, delete) are the administrator's,
// as Sowel's `isAdmin` (spec 077).
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowLeft,
  Box,
  ChevronDown,
  ChevronRight,
  Clock,
  Cpu,
  Link2,
  Pencil,
  Plus,
  RefreshCw,
  Settings,
  Sparkles,
  Trash2,
  Unlink,
  Zap,
} from "lucide-react";
import type { DeviceWithData } from "../../api";
import { ApiError } from "../../api/client";
import type { EquipmentWithDetails } from "../../types";
import { useDevices } from "../../store/useDevices";
import { useEquipments } from "../../store/useEquipments";
import { useZones } from "../../store/useZones";
import { apiErrorStatus, apiErrorText } from "../../lib/api-error";
import { formErrorText } from "../../lib/form-error";
import { tileClasses, familyOf } from "../../lib/equipment-family";
import { flattenZonesWithPath } from "../../lib/zone-path";
import { hashForZone } from "../../zones";
import { hashForDetail } from "../layout/admin-nav-items";
import { useAuth } from "../../store/useAuth";
import { RelativeTime } from "../RelativeTime";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, Modal } from "../ui/Modal";
import { HashLink } from "../ui/HashLink";
import { AddBindingModal } from "./AddBindingModal";
import { DeviceSelector, pickDevices } from "./DeviceSelector";
import { EnabledRow } from "./EnabledRow";
import { MeasurePanel } from "./MeasurePanel";
import { EquipmentForm } from "./EquipmentForm";
import { EquipmentStatusBadge } from "./EquipmentStatusBadge";
import { LightControl } from "./LightControl";
import { relayIsOn } from "../../lib/light-modules";
import { HeaterControl } from "./HeaterControl";
import { AppliancePanel } from "./AppliancePanel";
import { GateControl } from "./GateControl";
import { VmcControl } from "./VmcControl";
import { ShutterControl } from "./ShutterControl";
import { MissingBindingsModal } from "./MissingBindingsModal";
import { Sparkline } from "../history/Sparkline";
import { HistoryPanel } from "../history/HistoryPanel";
import { getHistory } from "../../api/history";
import { SensorValues } from "./SensorValues";
import { EnergyDataPanel } from "./EnergyDataPanel";
import { ElectricalMeteringPanel } from "./ElectricalMeteringPanel";
import { isSubmeterEquipment } from "../../lib/metering";
import {
  applyBindingPlan,
  computeBindingPlan,
  computeMissingBindings,
  readingsOfOthers,
  deviceDataBindings,
  fetchDevices,
  findMainOnOffOrder,
  isVirtualBinding,
  removeAllBindings,
} from "./bindingUtils";
import { SOLITE_EQUIPMENT_TYPES, TYPE_ICONS, TYPE_LABELS } from "./equipment-type-meta";
import { getAllBatteryBindings, getSensorBindings } from "./sensorUtils";

/** How long a refusal stays on screen. */
const ERROR_MS = 5000;

const BACK_LINK =
  "inline-flex items-center gap-1.5 text-small text-text-secondary hover:text-text mb-4";

/** The types that share Sowel's on/off control surface. */
const SWITCHABLE: readonly string[] = [
  "light_onoff",
  "light_dimmable",
  "light_color",
  "switch",
  // Spec 084: a water heater and a water valve are plain on/off relays; a heater has its own
  // control (eco / comfort) below.
  "water_heater",
  "water_valve",
  // Spec 091: a pool pump is a plain on/off relay.
  "pool_pump",
];

/** The types that take the shutter's control (spec 091): an awning, a door and a pool cover move as one. */
const SHUTTER_LIKE: readonly string[] = ["awning", "door", "pool_cover"];

/** A text shown for 5 s, then gone. */
function useFlash(): [string | null, (text: string) => void] {
  const [text, setText] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );
  const show = (next: string) => {
    setText(next);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setText(null), ERROR_MS);
  };
  return [text, show];
}

export function EquipmentDetailPage({
  equipmentId,
  from = null,
}: {
  equipmentId: string;
  /** The page the link came from (`#/equipments/<id>?from=dashboard`): Back returns there. */
  from?: "dashboard" | null;
}) {
  const { t } = useTranslation();
  const equipments = useEquipments((s) => s.equipments);
  const loaded = useEquipments((s) => s.loaded);
  const loadError = useEquipments((s) => s.error);
  const tree = useZones((s) => s.tree);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const equipment = equipments.find((e) => e.id === equipmentId);

  const [showEditForm, setShowEditForm] = useState(false);
  const [showAddDataBinding, setShowAddDataBinding] = useState(false);
  const [showAddOrderBinding, setShowAddOrderBinding] = useState(false);
  const [showChangeDevice, setShowChangeDevice] = useState(false);
  const [showBindings, setShowBindings] = useState(false);
  const [showMissingBindings, setShowMissingBindings] = useState(false);
  // What the plan would add to the equipment; counted only once the Bindings section is opened (one
  // read per bound device), `null` while unknown or when a read failed.
  const [missingCount, setMissingCount] = useState<number | null>(null);
  const [deleting, setDeleting] = useState(false);
  // Bindings whose removal is in flight: a second click sends nothing (a second DELETE answers 404).
  const [removing, setRemoving] = useState<ReadonlySet<string>>(new Set());
  const removingRef = useRef<Set<string>>(new Set());
  const [controlError, showControlError] = useFlash();
  const [bindingError, showBindingError] = useFlash();
  const [deleteError, showDeleteError] = useFlash();
  // The aliases the box keeps a history of (spec 116): the panel's rows and the sparklines'.
  const [historyAliases, setHistoryAliases] = useState<string[]>([]);

  const room = useMemo(() => {
    const zone = equipment
      ? flattenZonesWithPath(tree).find((z) => z.id === equipment.zoneId)
      : undefined;
    return zone ? { id: zone.id, name: zone.name } : null;
  }, [tree, equipment?.zoneId]);

  // Keyed on the bindings, not on the equipment: a reading replaces the equipment object, and the
  // count must not read every device again each time a sensor reports.
  const bindingSignature = equipment
    ? JSON.stringify({
        type: equipment.type,
        data: deviceDataBindings(equipment.dataBindings).map((b) => [
          b.id,
          b.deviceId,
          b.deviceDataId,
          b.alias,
        ]),
        orders: equipment.orderBindings.map((b) => [b.id, b.deviceId, b.deviceOrderId, b.alias]),
      })
    : "";

  // Read again when the bindings change: a binding added can bring a series.
  useEffect(() => {
    let live = true;
    getHistory(equipmentId)
      .then((r) => {
        if (live) setHistoryAliases(r.aliases);
      })
      .catch(() => {
        if (live) setHistoryAliases([]);
      });
    return () => {
      live = false;
    };
  }, [equipmentId, bindingSignature]);

  useEffect(() => {
    if (!showBindings || !equipment) return;
    let cancelled = false;
    const { type, orderBindings } = equipment;
    // The virtual binding of a gate or a pool cover (spec 091) has no device.
    const dataBindings = deviceDataBindings(equipment.dataBindings);
    const deviceIds = [
      ...new Set([...dataBindings.map((b) => b.deviceId), ...orderBindings.map((b) => b.deviceId)]),
    ];
    if (deviceIds.length === 0) {
      setMissingCount(0);
      return;
    }
    void fetchDevices(deviceIds).then((devices) => {
      if (cancelled) return;
      const others = readingsOfOthers(useEquipments.getState().equipments, equipment.id);
      setMissingCount(
        computeMissingBindings(devices, type, dataBindings, orderBindings, others).length,
      );
    });
    return () => {
      cancelled = true;
    };
    // `bindingSignature` is exactly the part of `equipment` this effect depends on.
  }, [showBindings, bindingSignature]);

  if (!equipment) {
    // Nothing before the first read: no flash of "not found".
    if (!loaded && !loadError) return null;
    // Our own delete went through: the page is leaving, no flash of "not found".
    if (deleting) return null;
    return (
      <div>
        <BackLink room={null} />
        <div className="flex flex-col items-center justify-center py-20 text-center">
          <div className="w-16 h-16 rounded-full bg-error/10 flex items-center justify-center mb-4">
            <Box size={28} strokeWidth={1.5} className="text-error" />
          </div>
          {loaded ? (
            <>
              <h3 className="text-lead font-medium text-text mb-1">
                {t("equipments.notFound.title")}
              </h3>
              <p className="text-small text-text-secondary">{t("equipments.notFound.message")}</p>
            </>
          ) : (
            <>
              <h3 className="text-lead font-medium text-text mb-1">
                {t("equipments.error.title")}
              </h3>
              <p className="text-small text-text-secondary max-w-[320px] mb-4">{loadError}</p>
              <button
                type="button"
                onClick={() => void useEquipments.getState().fetchEquipments()}
                className="px-4 py-2 bg-primary-fill text-white text-small font-medium rounded-sm hover:bg-primary-fill-hover transition-colors duration-150 ease-out"
              >
                {t("common.retry")}
              </button>
            </>
          )}
        </div>
      </div>
    );
  }

  // A refused order, for 5 seconds: the server's own text for a 502 or a 503, the translated text
  // when no answer came.
  const execute = async (alias: string, value: unknown): Promise<void> => {
    try {
      await useEquipments.getState().executeOrder(equipment.id, alias, value);
    } catch (err) {
      showControlError(
        err instanceof ApiError && err.status !== 0 && err.message
          ? err.message
          : apiErrorText(err),
      );
    }
  };

  const removeBinding = async (kind: "data" | "order", bindingId: string) => {
    if (removingRef.current.has(bindingId)) return;
    removingRef.current.add(bindingId);
    setRemoving(new Set(removingRef.current));
    try {
      const store = useEquipments.getState();
      if (kind === "data") await store.removeDataBinding(equipment.id, bindingId);
      else await store.removeOrderBinding(equipment.id, bindingId);
    } catch (err) {
      // Gone meanwhile (another browser): the list is read again.
      if (apiErrorStatus(err) === 404) void useEquipments.getState().fetchEquipments();
      showBindingError(formErrorText(err, t));
    } finally {
      removingRef.current.delete(bindingId);
      setRemoving(new Set(removingRef.current));
    }
  };

  const handleDelete = async () => {
    if (!window.confirm(t("equipments.deleteConfirm", { name: equipment.name }))) return;
    setDeleting(true);
    try {
      await useEquipments.getState().deleteEquipment(equipment.id);
      window.location.hash = "#/equipments";
    } catch (err) {
      if (apiErrorStatus(err) === 404) void useEquipments.getState().fetchEquipments();
      showDeleteError(formErrorText(err, t));
      setDeleting(false);
    }
  };

  const label = TYPE_LABELS[equipment.type];
  const sensorBindings = getSensorBindings(equipment.dataBindings);
  // The data the box keeps a history of (spec 116): the aliases `GET /history/:id` answers.
  const historyBindings = equipment.dataBindings.filter((b) => historyAliases.includes(b.alias));
  const showLight =
    SWITCHABLE.includes(equipment.type) &&
    equipment.enabled &&
    !!findMainOnOffOrder(equipment.orderBindings);

  return (
    <div>
      <BackLink room={room} from={from} />

      {/* Header: min-w-0 down the chain and wrap-anywhere, so a long name wraps on a phone. */}
      <div className="flex items-start justify-between gap-3 mb-4 sm:mb-8">
        <div className="flex items-center gap-3 min-w-0">
          <div
            aria-hidden="true"
            className={`w-10 h-10 shrink-0 rounded-md flex items-center justify-center ${tileClasses(familyOf(equipment), relayIsOn(equipment))}`}
          >
            {TYPE_ICONS[equipment.type] ?? <Box size={18} strokeWidth={1.5} />}
          </div>
          <div className="min-w-0">
            <div className="flex items-center gap-3 flex-wrap">
              <h1 className="min-w-0 wrap-anywhere">{equipment.name}</h1>
              <EquipmentStatusBadge
                status={equipment.status}
                reason={equipment.statusReason}
                size="md"
              />
            </div>
            <p className="text-small text-text-secondary wrap-anywhere">
              {label ? t(label) : equipment.type}
              {room && `, ${room.name}`}
              {!equipment.enabled && (
                <span className="text-warning-ink ml-2">{t("common.disabled")}</span>
              )}
            </p>
          </div>
        </div>
        {isAdmin && (
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() => setShowEditForm(true)}
              className="flex items-center gap-1.5 p-2 sm:px-3 sm:py-2 text-small font-medium text-text-secondary border border-border rounded-sm hover:bg-border-light transition-colors duration-150 cursor-pointer"
              title={t("common.edit")}
            >
              <Pencil size={14} strokeWidth={1.5} />
              <span className="hidden sm:inline">{t("common.edit")}</span>
            </button>
          </div>
        )}
      </div>

      {/* Controls: only while enabled. */}
      {showLight && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.controls")}</h3>
          <div className="flex flex-wrap items-center gap-3">
            <LightControl equipment={equipment} onExecuteOrder={execute} />
          </div>
          {controlError && (
            <p role="alert" className="text-caption text-error mt-2">
              {controlError}
            </p>
          )}
        </div>
      )}

      {/* Heater (spec 084): eco / comfort of a relay; only while enabled. */}
      {equipment.type === "heater" && equipment.enabled && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.controls")}</h3>
          <HeaterControl equipment={equipment} onExecuteOrder={execute} />
          {controlError && (
            <p role="alert" className="text-caption text-error mt-2">
              {controlError}
            </p>
          )}
        </div>
      )}

      {/* Gate (spec 091): its state and its one button; only while enabled. */}
      {equipment.type === "gate" && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.controls")}</h3>
          <GateControl equipment={equipment} onExecuteOrder={execute} />
          {controlError && (
            <p role="alert" className="text-caption text-error mt-2">
              {controlError}
            </p>
          )}
        </div>
      )}

      {/* Ventilation (spec 094): its speed selector; only while enabled. */}
      {equipment.type === "vmc" && equipment.enabled && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.controls")}</h3>
          <VmcControl equipment={equipment} onExecuteOrder={execute} />
          {controlError && (
            <p role="alert" className="text-caption text-error mt-2">
              {controlError}
            </p>
          )}
        </div>
      )}

      {/* Awning, door, pool cover (spec 091): the shutter's control; only while enabled. */}
      {SHUTTER_LIKE.includes(equipment.type) && equipment.enabled && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.controls")}</h3>
          <div className="flex flex-wrap items-center gap-3">
            <ShutterControl equipment={equipment} onExecuteOrder={execute} />
          </div>
          {controlError && (
            <p role="alert" className="text-caption text-error mt-2">
              {controlError}
            </p>
          )}
        </div>
      )}

      {/* Appliance (spec 091): its state and power, read only. */}
      {equipment.type === "appliance" && <AppliancePanel equipment={equipment} />}

      {/* Values: read, not sent, so also while disabled. */}
      {sensorBindings.length > 0 && (
        <div className="card p-4 mb-6">
          <h3 className="text-body font-semibold text-text mb-3">{t("equipments.values")}</h3>
          <SensorValues
            sensorBindings={sensorBindings}
            batteryBindings={getAllBatteryBindings(equipment.dataBindings)}
            layout="wrap"
          />
          {historyBindings.length > 0 && (
            <div className="mt-4 pt-3 border-t border-border-light">
              <p className="text-caption text-text-secondary mb-2">{t("equipments.history24h")}</p>
              <div className="flex flex-wrap gap-x-6 gap-y-2">
                {historyBindings.map((b) => (
                  <div key={b.id} className="flex items-center gap-2">
                    <span className="text-small text-text-tertiary">{b.alias}</span>
                    <Sparkline equipmentId={equipment.id} alias={b.alias} width={120} height={28} />
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* History (spec 116): one chart per recorded alias, from 6 hours to a year. */}
      {historyAliases.length > 0 && (
        <HistoryPanel
          equipmentId={equipment.id}
          bindings={equipment.dataBindings}
          aliases={historyAliases}
        />
      )}

      {/* Energy (spec 096, Sowel's spec 196): the counters and the live electrical measures, one
          card, hidden when neither section has anything to show. */}
      {(equipment.type === "main_energy_meter" ||
        equipment.type === "energy_production_meter" ||
        isSubmeterEquipment(equipment)) && (
        <div className="card p-4 mb-6 hidden has-[[data-energy-section]]:block">
          <h3 className="text-body font-semibold text-text flex items-center gap-2 mb-3">
            <Zap size={16} strokeWidth={1.5} className="text-text-tertiary" />
            {t("equipments.energy")}
          </h3>
          <div className="space-y-4">
            {equipment.computedData && (
              <EnergyDataPanel
                section
                computedData={equipment.computedData}
                status={equipment.status}
                statusReason={equipment.statusReason}
                isProduction={equipment.type === "energy_production_meter"}
              />
            )}
            <ElectricalMeteringPanel section equipment={equipment} />
          </div>
        </div>
      )}

      {/* Configuration: every setting is a collapsed row with a one-line summary. It is the
          administrator's, as Sowel's `isAdmin` (spec 077). */}
      {isAdmin && (
        <div className="card mb-6 divide-y divide-border-light">
          <div className="flex items-center gap-2 p-4">
            <Settings size={16} strokeWidth={1.5} className="text-text-tertiary" />
            <h3 className="text-body font-semibold text-text">{t("equipments.configuration")}</h3>
          </div>

          <EnabledRow equipmentId={equipment.id} enabled={equipment.enabled} />

          {/* A thermometer: what it measures, the room's air or something else (spec 245) */}
          <MeasurePanel
            equipment={equipment}
            onUpdated={() => void useEquipments.getState().fetchEquipments()}
          />

          <DevicesSection equipment={equipment} onChangeDevice={() => setShowChangeDevice(true)} />

          {/* Bindings */}
          <div>
            <button
              type="button"
              onClick={() => setShowBindings(!showBindings)}
              aria-expanded={showBindings}
              className="flex items-center gap-2 w-full p-4 text-left cursor-pointer"
            >
              {showBindings ? (
                <ChevronDown size={14} strokeWidth={1.5} className="text-text-tertiary" />
              ) : (
                <ChevronRight size={14} strokeWidth={1.5} className="text-text-tertiary" />
              )}
              <Link2 size={14} strokeWidth={1.5} className="text-text-tertiary" />
              <span className="text-small font-medium text-text-secondary">
                {t("equipments.bindings")}
              </span>
              <span className="text-micro text-text-tertiary">
                {t("equipments.bindingCount", {
                  count: equipment.dataBindings.length + equipment.orderBindings.length,
                })}
              </span>
            </button>

            {showBindings && (
              <div className="px-4 pb-4 space-y-4">
                {/* A device can start giving data long after the equipment was bound: the missing
                  ones are offered additively, nothing is rebuilt. */}
                {missingCount !== null && missingCount > 0 && (
                  <div className="flex items-center gap-2 px-3 py-2.5 rounded-sm bg-primary-light border border-primary/20">
                    <Sparkles size={14} strokeWidth={1.5} className="text-primary flex-shrink-0" />
                    <span className="flex-1 text-caption text-text-secondary">
                      {t("binding.missingAvailable", { count: missingCount })}
                    </span>
                    <button
                      type="button"
                      onClick={() => setShowMissingBindings(true)}
                      className="px-2 py-1 text-micro font-medium text-white bg-primary-fill hover:bg-primary-fill-hover rounded-sm transition-colors duration-150 flex-shrink-0"
                    >
                      {t("binding.missingReview")}
                    </button>
                  </div>
                )}

                {/* Data bindings */}
                <div>
                  <div className="flex items-center justify-between mb-2">
                    <h4 className="text-caption font-medium text-text-tertiary flex items-center gap-1.5">
                      <Link2 size={13} strokeWidth={1.5} />
                      {t("equipments.dataBindings")}
                    </h4>
                    <AddButton onClick={() => setShowAddDataBinding(true)} />
                  </div>
                  {equipment.dataBindings.length === 0 ? (
                    <p className="text-caption text-text-tertiary">{t("common.none")}</p>
                  ) : (
                    <div className="space-y-1">
                      {equipment.dataBindings.map((binding) => (
                        <div
                          key={binding.id}
                          data-testid="data-binding"
                          className="flex items-center gap-2 px-2.5 py-1.5 rounded-sm bg-border-light/50 text-caption group"
                        >
                          <span className="font-mono font-medium text-primary">
                            {binding.alias}
                          </span>
                          <span className="text-text-tertiary">({binding.category})</span>
                          <span className="text-text-tertiary">
                            {binding.deviceName}, {binding.key}
                          </span>
                          <span className="ml-auto tabular-nums text-text">
                            {binding.value !== null && binding.value !== undefined
                              ? String(binding.value)
                              : t("common.none")}
                            {binding.unit && (
                              <span className="text-text-tertiary ml-0.5">{binding.unit}</span>
                            )}
                          </span>
                          {!isVirtualBinding(binding) && (
                            <RemoveButton
                              onClick={() => void removeBinding("data", binding.id)}
                              disabled={removing.has(binding.id)}
                            />
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* Order bindings */}
                <div>
                  <div className="flex items-center justify-between mb-2">
                    <h4 className="text-caption font-medium text-text-tertiary flex items-center gap-1.5">
                      <Zap size={13} strokeWidth={1.5} />
                      {t("equipments.orderBindings")}
                    </h4>
                    <AddButton onClick={() => setShowAddOrderBinding(true)} />
                  </div>
                  {equipment.orderBindings.length === 0 ? (
                    <p className="text-caption text-text-tertiary">{t("common.none")}</p>
                  ) : (
                    <div className="space-y-1">
                      {equipment.orderBindings.map((binding) => (
                        <div
                          key={binding.id}
                          data-testid="order-binding"
                          className="flex items-center gap-2 px-2.5 py-1.5 rounded-sm bg-border-light/50 text-caption group"
                        >
                          <span className="font-mono font-medium text-text-secondary">
                            {binding.alias}
                          </span>
                          <span className="text-text-tertiary">({binding.type})</span>
                          <span className="text-text-tertiary">
                            {binding.deviceName}, {binding.key}
                          </span>
                          <RemoveButton
                            className="ml-auto"
                            onClick={() => void removeBinding("order", binding.id)}
                            disabled={removing.has(binding.id)}
                          />
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {bindingError && (
                  <p role="alert" className="text-caption text-error">
                    {bindingError}
                  </p>
                )}
              </div>
            )}
          </div>

          {/* Delete */}
          <div className="p-4">
            <button
              type="button"
              onClick={() => void handleDelete()}
              disabled={deleting}
              className="inline-flex items-center gap-1.5 text-small font-medium text-error hover:underline disabled:opacity-50 cursor-pointer"
            >
              <Trash2 size={14} strokeWidth={1.5} />
              {deleting ? t("common.deleting") : t("equipments.deleteEquipment")}
            </button>
            {deleteError && (
              <p role="alert" className="text-caption text-error mt-1">
                {deleteError}
              </p>
            )}
          </div>
        </div>
      )}

      {showEditForm && (
        <EquipmentForm
          title={t("equipments.editEquipment")}
          initial={{ name: equipment.name, type: equipment.type, zoneId: equipment.zoneId }}
          zones={tree}
          onSubmit={async (data) => {
            try {
              await useEquipments
                .getState()
                .updateEquipment(equipment.id, { name: data.name, zoneId: data.zoneId });
            } catch (err) {
              // Deleted meanwhile by another browser: the store is read again.
              if (apiErrorStatus(err) === 404) void useEquipments.getState().fetchEquipments();
              throw err;
            }
          }}
          onClose={() => setShowEditForm(false)}
        />
      )}

      {showMissingBindings && (
        <MissingBindingsModal
          equipmentId={equipment.id}
          equipmentType={equipment.type}
          dataBindings={deviceDataBindings(equipment.dataBindings)}
          orderBindings={equipment.orderBindings}
          onClose={() => setShowMissingBindings(false)}
          onAdded={() => {
            setShowMissingBindings(false);
            setMissingCount(null);
            void useEquipments.getState().fetchEquipments();
          }}
        />
      )}

      {showAddDataBinding && (
        <AddBindingModal
          mode="data"
          existingAliases={equipment.dataBindings.map((b) => b.alias)}
          equipmentType={equipment.type}
          onAdd={({ id, alias }) =>
            useEquipments.getState().addDataBinding(equipment.id, id, alias)
          }
          onClose={() => setShowAddDataBinding(false)}
        />
      )}

      {showAddOrderBinding && (
        <AddBindingModal
          mode="order"
          existingAliases={equipment.orderBindings.map((b) => b.alias)}
          equipmentType={equipment.type}
          onAdd={({ id, alias }) =>
            useEquipments.getState().addOrderBinding(equipment.id, id, alias)
          }
          onClose={() => setShowAddOrderBinding(false)}
        />
      )}

      {showChangeDevice && (
        <ChangeDeviceModal
          equipment={equipment}
          onDone={() => setShowChangeDevice(false)}
          onClose={() => setShowChangeDevice(false)}
        />
      )}
    </div>
  );
}

/**
 * Back to the page the link came from (the dashboard, Sowel's `equipmentLinkState`), else to the
 * equipment's room (Sowel's fallback), "Equipments" when the room is unknown.
 */
function BackLink({
  room,
  from = null,
}: {
  room: { id: string; name: string } | null;
  from?: "dashboard" | null;
}) {
  const { t } = useTranslation();
  if (from === "dashboard") {
    return (
      <HashLink href="#/dashboard" className={BACK_LINK}>
        <ArrowLeft size={14} strokeWidth={1.5} />
        {t("nav.dashboard")}
      </HashLink>
    );
  }
  return (
    <HashLink href={room ? hashForZone(room.id) : "#/equipments"} className={BACK_LINK}>
      <ArrowLeft size={14} strokeWidth={1.5} />
      {room ? room.name : t("nav.equipments")}
    </HashLink>
  );
}

function AddButton({ onClick }: { onClick: () => void }) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex items-center gap-1 px-2 py-1 text-micro font-medium text-primary border border-primary/30 rounded-sm hover:bg-primary-light transition-colors duration-150"
    >
      <Plus size={11} strokeWidth={1.5} />
      {t("common.add")}
    </button>
  );
}

/** The remove button of a binding row: on hover, and always on a touch screen. */
function RemoveButton({
  onClick,
  disabled = false,
  className = "",
}: {
  onClick: () => void;
  disabled?: boolean;
  className?: string;
}) {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={t("common.remove")}
      aria-label={t("common.remove")}
      className={`p-1 text-text-tertiary hover:text-error rounded-sm hover:bg-error/10 opacity-0 group-hover:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100 transition-opacity ${className}`}
    >
      <Unlink size={11} strokeWidth={1.5} />
    </button>
  );
}

/** Collapsible devices sub-section inside the Configuration card. */
export function DevicesSection({
  equipment,
  onChangeDevice,
}: {
  equipment: EquipmentWithDetails;
  onChangeDevice: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const devicesStore = useDevices((s) => s.devices);

  const deviceMap = new Map<
    string,
    { deviceId: string; deviceName: string; data: number; orders: number }
  >();
  const entryOf = (deviceId: string, deviceName: string) => {
    let entry = deviceMap.get(deviceId);
    if (!entry) {
      entry = { deviceId, deviceName, data: 0, orders: 0 };
      deviceMap.set(deviceId, entry);
    }
    return entry;
  };
  for (const db of deviceDataBindings(equipment.dataBindings)) {
    entryOf(db.deviceId, db.deviceName).data++;
  }
  for (const ob of equipment.orderBindings) entryOf(ob.deviceId, ob.deviceName).orders++;
  const devices = [...deviceMap.values()];

  return (
    <div>
      <div className="flex items-center">
        <button
          type="button"
          onClick={() => setOpen(!open)}
          aria-expanded={open}
          className="flex flex-1 min-w-0 items-center gap-2 p-4 text-left cursor-pointer"
        >
          {open ? (
            <ChevronDown size={14} strokeWidth={1.5} className="text-text-tertiary" />
          ) : (
            <ChevronRight size={14} strokeWidth={1.5} className="text-text-tertiary" />
          )}
          <Cpu size={14} strokeWidth={1.5} className="text-text-tertiary" />
          <span className="text-small font-medium text-text-secondary">
            {t("equipments.devices")}
          </span>
          <span className="text-micro text-text-tertiary">{devices.length}</span>
        </button>
        {open && (
          <button
            type="button"
            onClick={onChangeDevice}
            className="flex items-center gap-1 mr-4 px-2 py-1 text-micro font-medium text-primary border border-primary/30 rounded-sm hover:bg-primary-light transition-colors duration-150"
          >
            {devices.length > 0 ? (
              <>
                <RefreshCw size={11} strokeWidth={1.5} /> {t("equipments.changeDevice")}
              </>
            ) : (
              <>
                <Plus size={11} strokeWidth={1.5} /> {t("common.add")}
              </>
            )}
          </button>
        )}
      </div>

      {open && (
        <div className="px-4 pb-4">
          {devices.length === 0 ? (
            <p className="text-small text-text-tertiary">{t("equipments.noDevice")}</p>
          ) : (
            <div className="space-y-2">
              {devices.map((dev) => {
                const lastSeen = devicesStore[dev.deviceId]?.lastSeen ?? null;
                return (
                  <div
                    key={dev.deviceId}
                    className="flex items-center gap-3 px-3 py-2.5 rounded-sm bg-border-light/50"
                  >
                    <Cpu size={14} strokeWidth={1.5} className="text-text-tertiary flex-shrink-0" />
                    <div className="flex-1 min-w-0">
                      <HashLink
                        href={hashForDetail("devices", dev.deviceId)}
                        className="text-small font-medium text-text hover:text-primary"
                      >
                        {dev.deviceName}
                      </HashLink>
                      <div className="flex items-center gap-1 text-micro text-text-tertiary mt-0.5">
                        <Clock size={10} strokeWidth={1.5} />
                        <span>
                          {lastSeen ? <RelativeTime iso={lastSeen} /> : t("common.never")}
                        </span>
                      </div>
                    </div>
                    <span className="text-micro text-text-tertiary flex-shrink-0">
                      {dev.data > 0 && t("equipments.dataCount", { count: dev.data })}
                      {dev.data > 0 && dev.orders > 0 && ", "}
                      {dev.orders > 0 && t("equipments.orderCount", { count: dev.orders })}
                    </span>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * Chooses devices and replaces every binding of the equipment with what the type uses from them:
 * the bindings are removed one after the other, then the creation form's plan is written. The first
 * refusal stops it and shows the host's text; what was done so far stays (not atomic, as Sowel's).
 */
export function ChangeDeviceModal({
  equipment,
  onDone,
  onClose,
}: {
  equipment: EquipmentWithDetails;
  onDone: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [deviceIds, setDeviceIds] = useState<string[]>([]);
  const [devicesRead, setDevicesRead] = useState<DeviceWithData[] | null>(null);
  // The channel picked for each device that offers several (spec 093).
  const [candidateByDevice, setCandidateByDevice] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  const busy = useRef(false);
  const [error, setError] = useState<string | null>(null);

  // One of Sowel's 20 other types has no binding rules: its plan is always empty.
  const ruled = SOLITE_EQUIPMENT_TYPES.includes(equipment.type);
  const equipments = useEquipments((s) => s.equipments);
  const readElsewhere = useMemo(
    () => readingsOfOthers(equipments, equipment.id),
    [equipments, equipment.id],
  );
  const plan = useMemo(
    () =>
      computeBindingPlan(
        pickDevices(devicesRead ?? [], deviceIds),
        equipment.type,
        candidateByDevice,
        readElsewhere,
      ),
    [devicesRead, deviceIds, equipment.type, candidateByDevice, readElsewhere],
  );
  const canSave = deviceIds.length > 0 && plan.length > 0 && !saving;

  const handleConfirm = async () => {
    if (!canSave || busy.current) return;
    busy.current = true;
    setSaving(true);
    setError(null);
    try {
      await removeAllBindings(
        equipment.id,
        deviceDataBindings(equipment.dataBindings),
        equipment.orderBindings,
      );
      await applyBindingPlan(equipment.id, plan);
      await useEquipments.getState().fetchEquipments();
      onDone();
    } catch (err) {
      setError(formErrorText(err, t));
      // What was removed or written before the refusal shows in the bindings list.
      void useEquipments.getState().fetchEquipments();
    } finally {
      busy.current = false;
      setSaving(false);
    }
  };

  return (
    <Modal title={t("equipments.changeDevice")} onClose={onClose} maxWidth="max-w-[520px]">
      <div className="flex flex-col flex-1 overflow-hidden">
        <div className="p-6 overflow-y-auto flex-1">
          <p className="text-small text-text-secondary mb-4">
            {ruled ? t("equipments.changeDeviceDescription") : t("equipments.changeDeviceNoRules")}
          </p>
          <DeviceSelector
            equipmentType={equipment.type}
            selectedDeviceIds={deviceIds}
            onSelectionChange={setDeviceIds}
            onDevicesRead={setDevicesRead}
            onCandidateChange={setCandidateByDevice}
            readElsewhere={readElsewhere}
            reread={ruled && plan.length === 0}
          />
          {ruled && deviceIds.length > 0 && plan.length === 0 && devicesRead !== null && (
            <p className="text-small text-text-secondary mt-3">
              {t("equipments.form.nothingToBind")}
            </p>
          )}
          {error && (
            <p role="alert" className="text-small text-error mt-3">
              {error}
            </p>
          )}
        </div>

        <div className="flex justify-end gap-3 px-6 py-4 border-t border-border-light flex-shrink-0">
          <button type="button" onClick={onClose} className={BUTTON_SECONDARY}>
            {t("common.cancel")}
          </button>
          <button
            type="button"
            onClick={() => void handleConfirm()}
            disabled={!canSave}
            className={BUTTON_PRIMARY}
          >
            {saving ? t("common.saving") : t("common.save")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
