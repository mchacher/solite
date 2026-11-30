// Solite's own file: the page of one zone, laid out as Sowel's HomePage (451 lines, about 35
// modules, the 11-store WebSocket and a router; spec 069): the header (the name from `lg`, Sowel's
// ZoneHeroLead from `sm`), Sowel's ZoneAggregationPills, then two columns: Sowel's Panel with its
// "+" and the equipments grouped by family (ZoneEquipmentsView) on the left, the room's Behaviours
// panel (the modes slice, spec 071, and the recipes slice, spec 024) on the right; under the pills
// Sowel's ZoneCommands (spec 072). Cut: the Activity panel (the box has none). The "+" opens
// Sowel's equipment form with this room chosen (spec 018).
import { useCallback, useMemo, useState } from "react";
import { Home, Loader2, Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { EquipmentWithDetails, ZoneAggregatedData, ZoneWithChildren } from "../../types";
import { Panel } from "./Panel";
import { ZoneAggregationPills } from "./ZoneAggregationPills";
import { ZoneHeroLead } from "./ZoneHeroLead";
import { ZoneEquipmentsView } from "./ZoneEquipmentsView";
import { NewEquipmentForm } from "../equipments/NewEquipmentForm";
import { ZoneCommands, type ZoneOrder } from "./ZoneCommands";
import { executeZoneOrder } from "../../api/zones";
import { allSupportStop } from "../equipments/bindingUtils";
import { ZoneRecipesSection } from "../recipes/ZoneRecipesSection";
import { HashLink } from "../ui/HashLink";
import { useAuth } from "../../store/useAuth";

/** Sowel's empty state of a home with no zone (HomePage's `NoZonesState`), with a link to the Topology page. */
export function NoRoomState() {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center justify-center py-20 text-center">
      <div className="w-16 h-16 rounded-full bg-border-light flex items-center justify-center mb-4">
        <Home size={28} strokeWidth={1.5} className="text-text-tertiary" />
      </div>
      <h3 className="text-lead font-medium text-text mb-1">{t("home.welcome")}</h3>
      <p className="text-small text-text-secondary max-w-[320px]">{t("home.noZones")}</p>
      <HashLink
        href="#/zones"
        className="mt-4 inline-flex items-center gap-1.5 px-4 py-2 text-small font-medium text-white bg-primary-fill rounded-sm hover:bg-primary-fill-hover transition-colors duration-150"
      >
        {t("app.openTopology")}
      </HashLink>
    </div>
  );
}

/** Sowel's `ZoneNotFound` (HomePage): the address names a zone that is gone. */
export function ZoneNotFound() {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center justify-center py-20 text-center">
      <div className="w-16 h-16 rounded-full bg-error/10 flex items-center justify-center mb-4">
        <Home size={28} strokeWidth={1.5} className="text-error" />
      </div>
      <h3 className="text-lead font-medium text-text mb-1">{t("home.zoneNotFound")}</h3>
      <p className="text-small text-text-secondary max-w-[320px] mb-4">{t("home.zoneDeleted")}</p>
      <HashLink
        href="#/"
        className="px-4 py-2 bg-primary-fill text-white text-small font-medium rounded-sm hover:bg-primary-fill-hover transition-colors duration-150"
      >
        {t("home.backToHome")}
      </HashLink>
    </div>
  );
}

/** Sowel's loading state of the zone page: a centred spinner while the zones are read. */
export function ZoneLoading() {
  const { t } = useTranslation();
  return (
    <div className="flex items-center justify-center py-20">
      <Loader2
        size={24}
        className="animate-spin text-text-tertiary"
        role="status"
        aria-label={t("common.loading")}
      />
    </div>
  );
}

/** The ids of a zone and of every zone under it (Sowel's `collectZoneAndDescendantIds`). */
function collectZoneAndDescendantIds(zone: ZoneWithChildren): string[] {
  return [zone.id, ...zone.children.flatMap(collectZoneAndDescendantIds)];
}

export function ZonePage({
  zone,
  aggregate,
  equipments,
  allEquipments,
  onExecuteOrder,
  empty,
}: {
  zone: ZoneWithChildren;
  aggregate: ZoneAggregatedData | undefined;
  /** The equipments of this zone, not of its sub-zones. */
  equipments: EquipmentWithDetails[];
  /** Every equipment of the home: the Stop button of the commands looks at the shutters of the
   *  zone and of its sub-zones. Defaults to `equipments`. */
  allEquipments?: EquipmentWithDetails[];
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  /** True when the tool has no room yet (only the root zone). */
  empty?: boolean;
}) {
  const { t } = useTranslation();
  // The "+" and the empty state's link are the administrator's, as Sowel's `isAdmin` (spec 077).
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const [adding, setAdding] = useState(false);
  const [commandLoading, setCommandLoading] = useState<ZoneOrder | null>(null);
  const scope = allEquipments ?? equipments;

  // Stop is hidden when a shutter of the zone or its sub-zones cannot really stop (Sowel's rule).
  const hasStoppableShutters = useMemo(() => {
    const ids = new Set(collectZoneAndDescendantIds(zone));
    return allSupportStop(scope.filter((e) => e.type === "shutter" && ids.has(e.zoneId)));
  }, [zone, scope]);

  // A failure is silent, as Sowel's: the devices' states show what happened.
  const handleCommand = useCallback(
    async (order: ZoneOrder) => {
      setCommandLoading(order);
      try {
        await executeZoneOrder(zone.id, order);
      } catch {
        // Silently handle: the user sees the result through the live updates.
      } finally {
        setCommandLoading(null);
      }
    },
    [zone.id],
  );

  if (empty) return <NoRoomState />;

  return (
    <div>
      {/* Zone header: the lead from 640 px, the name from 1024 px (below it the top bar names the
          room). */}
      <div className="hidden sm:block max-w-[1200px] mb-3">
        <h1 className="hidden lg:block">{zone.name}</h1>
        <ZoneHeroLead zone={zone} aggData={aggregate} />
      </div>

      <div className="max-w-[1200px] mb-5">
        {aggregate && <ZoneAggregationPills data={aggregate} zoneId={zone.id} />}
        {aggregate && (aggregate.lightsTotal > 0 || aggregate.shuttersTotal > 0) && (
          <div className="mt-3">
            <ZoneCommands
              hasLights={aggregate.lightsTotal > 0}
              hasShutters={aggregate.shuttersTotal > 0}
              hasStoppableShutters={hasStoppableShutters}
              loading={commandLoading}
              onCommand={handleCommand}
            />
          </div>
        )}
      </div>

      {/* Equipments (left) and the Recipes panel (right): two columns on a desktop, stacked on a
          phone. `min-w-0` keeps long content from overriding the 1.5fr / 1fr ratio. */}
      <div className="max-w-[1200px] grid grid-cols-1 lg:grid-cols-[1.5fr_1fr] items-start gap-6">
        <Panel
          title={t("app.equipments")}
          count={equipments.length > 0 ? equipments.length : undefined}
          headerRight={
            isAdmin ? (
              <button
                type="button"
                onClick={() => setAdding(true)}
                className="w-8 h-8 inline-flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:text-primary hover:border-primary transition-colors duration-150"
                title={t("equipments.createEquipment")}
                aria-label={t("equipments.createEquipment")}
              >
                <Plus size={16} strokeWidth={1.5} />
              </button>
            ) : undefined
          }
        >
          <ZoneEquipmentsView
            zoneName={zone.name}
            equipments={equipments}
            onExecuteOrder={onExecuteOrder}
            onAdd={isAdmin ? () => setAdding(true) : undefined}
          />
        </Panel>

        <div className="space-y-6 min-w-0">
          <ZoneRecipesSection
            zoneId={zone.id}
            zoneName={zone.name}
            equipments={equipments}
            aggregate={aggregate}
          />
        </div>
      </div>

      {adding && <NewEquipmentForm defaultZoneId={zone.id} onClose={() => setAdding(false)} />}
    </div>
  );
}
