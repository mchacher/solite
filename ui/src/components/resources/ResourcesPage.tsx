// The Resources page (spec 073, R2): the one Resources card (spec 113: the lines over time, the
// Recipes and Storage bars and their details) and, under it, the Health card of spec 065, on their
// own page. Solite's own (Sowel has no such page).
import { useTranslation } from "react-i18next";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { SupervisorCard } from "../settings/SupervisorCard";
import { ResourcesCard } from "./ResourcesCard";

export function ResourcesPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} mb-3 lg:mb-5`}>{t("nav.resources")}</h1>
      <div className="space-y-6 max-w-[720px]">
        <ResourcesCard />
        <SupervisorCard />
      </div>
    </div>
  );
}
