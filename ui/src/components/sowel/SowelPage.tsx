// The Sowel page (spec 073, R2): the Link with Sowel card of spec 064, on its own page. Sowel lists
// its integrations in this group; the box's one link to a Sowel is here.
import { useTranslation } from "react-i18next";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { SowelCard } from "../settings/SowelCard";

export function SowelPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} text-display font-semibold text-text mb-4`}>
        {t("nav.sowel")}
      </h1>
      <div className="space-y-6 max-w-[720px]">
        <SowelCard />
      </div>
    </div>
  );
}
