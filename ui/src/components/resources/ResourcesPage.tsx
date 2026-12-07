// The Resources page (spec 073, R2): the Resources card (four bars and their detail), the "Health
// over time" card under it (spec 112) and the Health card of spec 068, on their own page. Solite's
// own (Sowel has no such page).
import { useTranslation } from "react-i18next";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { ResourcesCard } from "../settings/ResourcesCard";
import { HealthTrendsCard } from "./HealthTrendsCard";
import { SupervisorCard } from "../settings/SupervisorCard";

export function ResourcesPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} mb-3 lg:mb-5`}>{t("nav.resources")}</h1>
      <div className="space-y-6 max-w-[720px]">
        <ResourcesCard />
        <HealthTrendsCard />
        <SupervisorCard />
      </div>
    </div>
  );
}
