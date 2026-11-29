// The Version page (spec 073, R2): Sowel's `VersionPage` holds one `VersionCard` (the running version,
// the check, the update); here the version badge row of spec 068 sits in that card. Solite's
// additions follow it: the Updates card (daily check, manifest address, signed file) and Restart.
import { useTranslation } from "react-i18next";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { RestartCard } from "../settings/RestartCard";
import { VersionBadge } from "../settings/VersionBadge";
import { UpdatesCard } from "./UpdatesCard";

export function VersionPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} text-display font-semibold text-text mb-4`}>
        {t("nav.version")}
      </h1>
      <div className="space-y-6 max-w-[720px]">
        <section className="card p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-body font-semibold text-text">{t("nav.version")}</h2>
            <VersionBadge />
          </div>
        </section>
        <UpdatesCard />
        <RestartCard />
      </div>
    </div>
  );
}
