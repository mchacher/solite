// Solite's own file (spec 115, R1): the strip of the Devices page while pairing is open: the
// pulsing dot, what to do, the count of devices found, the countdown and "Stop". Built from
// Sowel's tokens only. The text wraps above the countdown and "Stop" on a phone.
import { useTranslation } from "react-i18next";
import { usePairing } from "../../store/usePairing";

export function PairingStrip({ found }: { found: number }) {
  const { t } = useTranslation();
  const remaining = usePairing((s) => s.remaining);

  return (
    <div
      role="status"
      className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 mb-4 px-4 py-2.5 rounded-md bg-primary-light border border-primary/20"
    >
      <p className="flex items-center gap-2 text-small text-text">
        <span
          aria-hidden="true"
          className="inline-block w-2 h-2 shrink-0 rounded-full bg-primary motion-safe:animate-pulse"
        />
        <span>{t("devices.pairing.allowed")}</span>
        {found > 0 && (
          <span className="font-medium text-primary">
            {t("devices.pairing.found", { count: found })}
          </span>
        )}
      </p>
      <div className="flex items-center gap-3">
        <span className="text-small text-text-secondary tabular-nums">
          {t("devices.pairing.seconds", { count: remaining })}
        </span>
        <button
          type="button"
          onClick={() => void usePairing.getState().stop()}
          className="px-3 py-1.5 rounded-sm border border-border bg-surface text-small font-medium text-text hover:bg-border-light"
        >
          {t("devices.pairing.stop")}
        </button>
      </div>
    </div>
  );
}
