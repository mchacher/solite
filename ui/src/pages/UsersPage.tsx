// Ported from Sowel ui/src/pages/UsersPage.tsx (Sowel commit e706a146, UI 1.92.0, spec 220): the
// accounts of the box. Cut: the shared access switch (`SharedAccessSettings`; the box has none).
// Changed: the page's own padding (Solite's `main` has it already).
import { useTranslation } from "react-i18next";
import { useAuth } from "../store/useAuth";
import { UserManagementSection } from "../components/settings/UserManagementSection";
import { TOP_LEVEL_H1 } from "../lib/page-title";

/** Administration > Users: the accounts, for an administrator. */
export function UsersPage() {
  const { t } = useTranslation();
  const currentUserId = useAuth((s) => s.user?.id ?? "");

  return (
    <div>
      <div className="mb-3 lg:mb-5">
        <h1 className={TOP_LEVEL_H1}>{t("nav.users")}</h1>
      </div>
      <div className="max-w-[720px] space-y-6">
        <UserManagementSection currentUserId={currentUserId} />
      </div>
    </div>
  );
}
