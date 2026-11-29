// Ported from Sowel ui/src/components/system/UpdateOverlay.tsx (Sowel commit ac08a331), spec 068.
// Changed: the state is `useUpdateEvents` and `useLive` (Sowel's `useWebSocket`); the failure text
// is shown to administrators only, as Sowel's `showReason`; `reload` is replaced in tests; a restart has its own title and text; the box's last
// `system.update.progress` message shows under the text; a poll never runs while another does and
// gives up after 5 s (the box's update request blocks, and a restarting box may hang a request).
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Loader2, RefreshCw } from "lucide-react";
import { useUpdateEvents, type UpdateFailure } from "../../store/useUpdateEvents";
import { useLive } from "../../store/useLive";
import { useAuth } from "../../store/useAuth";
import { getHealth } from "../../api";
import { isSwapDone, type Baseline } from "../../lib/update-swap";

/** The gap between two polls of `/health`, and how long one may take. */
const POLL_GAP_MS = 3000;
const POLL_TIMEOUT_MS = 5000;
/** After this long the "Reload now" button shows; the polling goes on. */
const FALLBACK_MS = 3 * 60 * 1000;

/**
 * Full-screen overlay shown during a self-update or a restart: visible while `inProgress` is true
 * in the store. A failed update takes the same slot: the spinner vanishing on its own reads like a
 * successful update that forgot to reload, and the reason is the one thing the user cannot guess.
 */
export function UpdateOverlay({
  reload = () => window.location.reload(),
}: {
  reload?: () => void;
}) {
  const inProgress = useUpdateEvents((s) => s.inProgress);
  const failure = useUpdateEvents((s) => s.failure);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  if (failure) return <FailedOverlay failure={failure} showReason={isAdmin} />;
  if (!inProgress) return null;
  return <ActiveOverlay reload={reload} />;
}

/** Every role is told how it ended; only an administrator gets the reason (Sowel redacts it). */
function FailedOverlay({ failure, showReason }: { failure: UpdateFailure; showReason: boolean }) {
  const { t } = useTranslation();
  const dismiss = useUpdateEvents((s) => s.dismissFailure);
  const isRestart = failure.operation === "restart";

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center bg-background/95 backdrop-blur-sm">
      <div className="text-center max-w-md px-6">
        <AlertTriangle size={56} className="mx-auto mb-6 text-error" strokeWidth={1.5} />
        <h2 className="text-title font-semibold text-text mb-3">
          {t(isRestart ? "update.restartFailedTitle" : "update.failedTitle")}
        </h2>
        {showReason && (
          <p className="text-small font-mono text-text-secondary leading-relaxed break-words text-left bg-background rounded-md p-3">
            {failure.message}
          </p>
        )}
        <p className="mt-3 text-small text-text-secondary leading-relaxed">
          {t(isRestart ? "update.restartFailedHint" : "update.failedHint")}
        </p>
        <button
          onClick={dismiss}
          className="mt-6 px-4 py-2 mx-auto text-small font-medium bg-primary-fill text-white rounded-sm hover:bg-primary-fill-hover transition-colors cursor-pointer"
        >
          {t("common.close")}
        </button>
      </div>
    </div>
  );
}

function ActiveOverlay({ reload }: { reload: () => void }) {
  const { t } = useTranslation();
  const liveStatus = useLive((s) => s.status);
  const progress = useUpdateEvents((s) => s.progress);
  const operation = useUpdateEvents((s) => s.operation);
  const [showFallback, setShowFallback] = useState(false);
  // The store already knows the running version for an update (the badge offered it), so it is
  // set before the first request goes out.
  const baselineRef = useRef<Baseline>({
    mountedAt: 0,
    boot: null,
    version: useUpdateEvents.getState().version?.current ?? null,
  });
  const cancelled = useRef(false);
  const busy = useRef(false);

  /** One poll of `/health`, never two at once, each ended after 5 s. */
  const poll = async () => {
    if (busy.current) return;
    busy.current = true;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), POLL_TIMEOUT_MS);
    const sentAt = Date.now();
    try {
      const health = await getHealth(controller.signal);
      if (cancelled.current) return;
      if (isSwapDone(baselineRef.current, health, sentAt, Date.now())) reload();
    } catch {
      // The box is restarting: keep polling.
    } finally {
      clearTimeout(timer);
      busy.current = false;
    }
  };

  // Record the baseline, then poll until another process answers.
  useEffect(() => {
    cancelled.current = false;
    baselineRef.current.mountedAt = Date.now();
    void poll();
    const intervalId = setInterval(() => void poll(), POLL_GAP_MS);
    const fallbackTimer = setTimeout(() => {
      if (!cancelled.current) setShowFallback(true);
    }, FALLBACK_MS);
    return () => {
      cancelled.current = true;
      clearInterval(intervalId);
      clearTimeout(fallbackTimer);
    };
  }, []);

  // Belt and suspenders: check again as soon as the live stream reconnects.
  const previous = useRef(liveStatus);
  useEffect(() => {
    const was = previous.current;
    previous.current = liveStatus;
    if (liveStatus === "open" && was !== "open") void poll();
  }, [liveStatus]);

  const restarting = operation === "restart";

  return (
    <div className="fixed inset-0 z-[100] flex items-center justify-center bg-background/95 backdrop-blur-sm">
      <div className="text-center max-w-md px-6">
        <Loader2 size={56} className="animate-spin mx-auto mb-6 text-primary" strokeWidth={1.5} />
        <h2 className="text-title font-semibold text-text mb-3">
          {t(restarting ? "update.restartingTitle" : "update.overlayTitle")}
        </h2>
        <p className="text-body text-text-secondary leading-relaxed">
          {t(restarting ? "update.restartingMessage" : "update.overlayMessage")}
        </p>
        {progress && (
          <p data-testid="update-progress" className="mt-3 text-small text-text-tertiary">
            {progress}
          </p>
        )}
        {showFallback && (
          <button
            onClick={reload}
            className="mt-6 flex items-center gap-2 px-4 py-2 mx-auto text-small font-medium bg-primary-fill text-white rounded-sm hover:bg-primary-fill-hover transition-colors cursor-pointer"
          >
            <RefreshCw size={14} />
            {t("update.overlayReload")}
          </button>
        )}
      </div>
    </div>
  );
}
