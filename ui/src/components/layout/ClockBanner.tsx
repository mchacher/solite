// Solite's own: the line under the top bar while the box does not know the time.
import { Clock } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useClock } from "../../store/useClock";

export function ClockBanner() {
  const { t } = useTranslation();
  const waiting = useClock((s) => s.waiting);
  if (!waiting) return null;
  return (
    <div
      role="status"
      className="flex items-center gap-2 px-4 md:px-6 py-2 bg-warning/10 text-warning-ink text-small border-b border-border-light"
    >
      <Clock size={16} aria-hidden="true" className="shrink-0" />
      <span className="min-w-0">{t("clock.notSet")}</span>
    </div>
  );
}
