// Solite's own file: the page of one zone, laid out as Sowel's HomePage (451 lines, about 35
// modules, the 11-store WebSocket and a router; spec 069): the header (the name from `lg`, Sowel's
// ZoneHeroLead from `sm`), Sowel's ZoneAggregationPills, then two columns: Sowel's Panel with its
// "+" and the equipments grouped by family (ZoneEquipmentsView) on the left, the room's Behaviours
// panel (the modes slice, spec 071, and the recipes slice, spec 024) on the right. Cut: the zone
// commands and the Activity panel (the box has neither). The "+" opens Sowel's equipment form with this room chosen (spec 018).
import { useState } from "react";
import { Home, Plus } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { EquipmentWithDetails, ZoneAggregatedData, ZoneWithChildren } from "../../types";
import { Panel } from "./Panel";
import { ZoneAggregationPills } from "./ZoneAggregationPills";
import { ZoneHeroLead } from "./ZoneHeroLead";
import { ZoneEquipmentsView } from "./ZoneEquipmentsView";
import { NewEquipmentForm } from "../equipments/NewEquipmentForm";
import { ZoneRecipesSection } from "../recipes/ZoneRecipesSection";
import { HashLink } from "../ui/HashLink";

/** Sowel's empty state of a home with no zone (HomePage's `NoZonesState`), with a link to the Topology page. */
export function NoRoomState() {
  const { t } = useTranslation();
  return (
    <div className="flex flex-col items-center justify-center py-20 text-center">
      <div className="w-16 h-16 rounded-full bg-border-light flex items-center justify-center mb-4">
        <Home size={28} strokeWidth={1.5} className="text-text-tertiary" />
      </div>
      <h3 className="text-lead font-medium text-text mb-1">{t("zones.empty.title")}</h3>
      <p className="text-small text-text-secondary max-w-[320px]">{t("zones.empty.message")}</p>
      <HashLink
        href="#/zones"
        className="mt-4 inline-flex items-center gap-1.5 px-4 py-2 text-small font-medium text-white bg-primary-fill rounded-sm hover:bg-primary-fill-hover transition-colors duration-150"
      >
        {t("app.openTopology")}
      </HashLink>
    </div>
  );
}

export function ZonePage({
  zone,
  aggregate,
  equipments,
  onExecuteOrder,
  empty,
}: {
  zone: ZoneWithChildren;
  aggregate: ZoneAggregatedData | undefined;
  /** The equipments of this zone, not of its sub-zones. */
  equipments: EquipmentWithDetails[];
  onExecuteOrder: (equipmentId: string, alias: string, value: unknown) => Promise<void>;
  /** True when the tool has no room yet (only the root zone). */
  empty?: boolean;
}) {
  const { t } = useTranslation();
  const [adding, setAdding] = useState(false);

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
      </div>

      {/* Equipments (left) and the Recipes panel (right): two columns on a desktop, stacked on a
          phone. `min-w-0` keeps long content from overriding the 1.5fr / 1fr ratio. */}
      <div className="max-w-[1200px] grid grid-cols-1 lg:grid-cols-[1.5fr_1fr] items-start gap-6">
        <Panel
          title={t("app.equipments")}
          count={equipments.length > 0 ? equipments.length : undefined}
          headerRight={
            <button
              type="button"
              onClick={() => setAdding(true)}
              className="w-8 h-8 inline-flex items-center justify-center rounded-sm border border-border bg-surface text-text-secondary hover:text-primary hover:border-primary transition-colors duration-150"
              title={t("equipments.createEquipment")}
              aria-label={t("equipments.createEquipment")}
            >
              <Plus size={16} strokeWidth={1.5} />
            </button>
          }
        >
          <ZoneEquipmentsView
            zoneName={zone.name}
            equipments={equipments}
            onExecuteOrder={onExecuteOrder}
            onAdd={() => setAdding(true)}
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
