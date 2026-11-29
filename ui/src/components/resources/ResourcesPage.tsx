// The Resources page (spec 073, R2): the Resources card (four bars and their detail) and the Health
// card of spec 068, on their own page. Solite's own (Sowel has no such page).
import { useTranslation } from "react-i18next";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { ResourcesCard } from "../settings/ResourcesCard";
import { SupervisorCard } from "../settings/SupervisorCard";

export function ResourcesPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} text-display font-semibold text-text mb-4`}>
        {t("nav.resources")}
      </h1>
      <div className="space-y-6 max-w-[720px]">
        <ResourcesCard />
        <SupervisorCard />
      </div>
    </div>
  );
}
