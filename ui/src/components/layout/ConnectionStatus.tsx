// Ported from Sowel ui/src/components/layout/ConnectionStatus.tsx (Sowel commit 2d360726). Changed: the
// switch point `lg` is `md` (Solite's sidebar switch point).
import { useLinkDegraded } from "../../hooks/useTopBarState";
import { Wifi, WifiOff } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useLive } from "../../store/useLive";

/**
 * WebSocket link indicator, shown only when the link is degraded (spec 196,
 * FR-6): nothing while connected, and nothing during the first 3 s of a
 * reconnection either, so the routine disconnected → connecting → connected
 * cycle (and the first render, before the socket opens) does not flash in the
 * top bar. Integration-level errors go through the alarms pill (AlarmsSheet).
 */
export function ConnectionStatus() {
  const { t } = useTranslation();
  const { shown, disconnected } = useLinkDegraded();
  const busy = useLive((s) => s.busy);

  if (!shown) return null;

  // Solite's: the box has four seats, and says so (the word then shows on a phone too).
  const label = busy
    ? t("status.tooManyScreens")
    : disconnected
      ? t("status.disconnected")
      : t("status.connecting");
  const Icon = disconnected ? WifiOff : Wifi;

  // Icon only below md, in a 44 px box; icon and word on desktop.
  return (
    <div
      role="status"
      aria-label={label}
      title={label}
      className={`flex items-center justify-center gap-1.5 min-h-11 min-w-11 md:min-h-0 md:min-w-0 text-caption font-medium ${
        disconnected || busy ? "text-error" : "text-warning-ink"
      }`}
    >
      <Icon size={16} strokeWidth={1.5} aria-hidden="true" />
      <span className={busy ? "" : "hidden md:inline"} aria-hidden="true">
        {label}
      </span>
    </div>
  );
}
