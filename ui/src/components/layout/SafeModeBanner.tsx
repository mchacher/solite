// Solite's own (spec 092): the line under the top bar while the box is in safe mode.
import { AlertTriangle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useSupervisor } from "../../store/useSupervisor";
import { useAuth } from "../../store/useAuth";

export function SafeModeBanner() {
  const { t } = useTranslation();
  const mode = useSupervisor((s) => s.status?.mode);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  // Not read yet, or normal: nothing. Any other value, known or not, is a safe mode.
  if (!mode || mode === "normal") return null;
  return (
    <div
      role="status"
      className="flex flex-wrap items-center gap-x-2 gap-y-1 px-4 md:px-6 py-2 bg-error text-on-status text-small border-b border-border-light"
    >
      <AlertTriangle size={16} aria-hidden="true" className="shrink-0" />
      <span className="flex-1 min-w-0">
        {t(mode === "safe-bare" ? "supervisor.banner.safe-bare" : "supervisor.banner.safe")}
      </span>
      {isAdmin && (
        <a href="#/resources" className="underline font-medium">
          {t("supervisor.banner.health")}
        </a>
      )}
    </div>
  );
}
