// Ported from Sowel ui/src/pages/SettingsPage.tsx, `VersionBadge` (Sowel commit ac08a331), spec 068.
// Changed: the version lives in `useUpdateEvents` (the pill and the dot read it too); no Docker
// fields; the confirmation is Solite's Modal; the click opens the update overlay at once, because
// the box's update request answers only once the image is installed (up to about 10 minutes); a
// release the box cannot install from this version (its `minVersion` is above) gets a notice and
// no red button; a check that finds nothing says so for 5 s (Sowel shows none).
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowUpCircle, ExternalLink, Loader2, RefreshCw } from "lucide-react";
import { checkSystemVersion, triggerSystemUpdate } from "../../api";
import { ApiError } from "../../api/client";
import { serverErrorText } from "../../lib/form-error";
import { compareVersions } from "../../lib/version";
import {
  refreshVersion,
  selectUpdateAvailable,
  useUpdateEvents,
} from "../../store/useUpdateEvents";
import { BUTTON_SECONDARY, Modal } from "../ui/Modal";

/** How long the line under the header stays after a check. */
const NOTICE_MS = 5000;

export function VersionBadge() {
  const { t } = useTranslation();
  const info = useUpdateEvents((s) => s.version);
  const loadError = useUpdateEvents((s) => s.versionError);
  const available = useUpdateEvents(selectUpdateAvailable);
  const [checking, setChecking] = useState(false);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [dialogError, setDialogError] = useState("");
  const [notice, setNotice] = useState<{ text: string; error: boolean } | null>(null);
  const noticeTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    void refreshVersion();
    return () => {
      if (noticeTimer.current) clearTimeout(noticeTimer.current);
    };
  }, []);

  // The badge is the whole card: say it is loading, or why it could not be read, instead of
  // leaving an empty card (as Sowel's VersionBadge).
  if (!info) {
    return loadError ? (
      <p role="alert" className="text-small text-error">
        {t("version.card.loadFailed", { error: loadError })}
      </p>
    ) : (
      <Loader2
        size={16}
        className="animate-spin text-text-tertiary"
        role="status"
        aria-label={t("common.loading")}
      />
    );
  }

  const show = (text: string, error: boolean) => {
    setNotice({ text, error });
    if (noticeTimer.current) clearTimeout(noticeTimer.current);
    noticeTimer.current = setTimeout(() => setNotice(null), NOTICE_MS);
  };

  const handleCheckNow = async () => {
    setNotice(null);
    setChecking(true);
    try {
      const updated = await checkSystemVersion();
      useUpdateEvents.getState().setVersion(updated);
      if (updated.latest === null || compareVersions(updated.latest, updated.current) <= 0) {
        show(t("update.upToDate"), false);
      }
    } catch (err) {
      show(serverErrorText(err, t), true);
    } finally {
      setChecking(false);
    }
  };

  const handleConfirmUpdate = async () => {
    setDialogError("");
    setConfirmOpen(false);
    // The overlay opens now: the request below blocks until the image is installed.
    useUpdateEvents.getState().begin("update");
    try {
      await triggerSystemUpdate();
    } catch (err) {
      if (err instanceof ApiError && err.fromServer && err.status >= 400) {
        if (err.status === 500) {
          // A failure after the overlay opened (Sowel's failed overlay).
          useUpdateEvents.getState().setFailure({ message: err.message, operation: "update" });
          return;
        }
        useUpdateEvents.getState().abort();
        setDialogError(serverErrorText(err, t));
        setConfirmOpen(true);
        return;
      }
      // A lost connection: the box may be restarting, the overlay's polling decides.
    }
  };

  const blocked =
    info.latest !== null && !available && compareVersions(info.latest, info.current) > 0;
  const notesUrl = info.releaseUrl ? info.releaseUrl : null;

  return (
    <>
      <div className="flex items-center gap-2">
        <span className="text-small font-mono text-primary px-2.5 py-1 bg-primary-light rounded-sm">
          v{info.current}
        </span>

        <button
          type="button"
          onClick={handleCheckNow}
          disabled={checking}
          className="p-1 text-text-tertiary hover:text-text-secondary rounded-sm hover:bg-border-light transition-colors cursor-pointer disabled:opacity-50"
          title={t("update.checkNow")}
          aria-label={t("update.checkNow")}
        >
          {checking ? <Loader2 size={12} className="animate-spin" /> : <RefreshCw size={12} />}
        </button>

        {available && info.latest && (
          <button
            type="button"
            onClick={() => {
              setDialogError("");
              setConfirmOpen(true);
            }}
            className="flex items-center gap-1.5 px-2.5 py-1 text-micro font-medium text-error hover:bg-error/10 rounded-sm transition-colors cursor-pointer"
          >
            <ArrowUpCircle size={12} />v{info.latest}
          </button>
        )}

        {blocked && info.latest && (
          <span
            data-testid="update-blocked"
            title={t("update.blocked")}
            className="flex items-center gap-1 px-2.5 py-1 text-micro font-medium text-text-tertiary"
          >
            v{info.latest}
            {notesUrl && (
              <a
                href={notesUrl}
                target="_blank"
                rel="noopener noreferrer"
                aria-label={t("update.blocked")}
                className="text-primary hover:underline"
              >
                <ExternalLink size={10} />
              </a>
            )}
          </span>
        )}
      </div>

      {notice && (
        <p
          role="status"
          className={`mt-2 text-caption ${notice.error ? "text-error" : "text-text-secondary"}`}
        >
          {notice.text}
        </p>
      )}

      {confirmOpen && info.latest && (
        <Modal
          title={t("update.confirmTitle", { version: info.latest })}
          onClose={() => setConfirmOpen(false)}
        >
          <div className="px-6 py-4">
            <p className="text-body text-text-secondary">
              {t("settings.updateConfirm", { version: info.latest })}
            </p>
            {notesUrl && (
              <a
                href={notesUrl}
                target="_blank"
                rel="noopener noreferrer"
                className="inline-flex items-center gap-1 mt-2 text-small text-primary hover:underline"
              >
                {t("settings.updateNotes")}
                <ExternalLink size={14} strokeWidth={1.5} />
              </a>
            )}
            {dialogError && (
              <div className="mt-3 p-3 bg-error/10 border border-error/30 rounded-sm">
                <p className="text-small text-error">{dialogError}</p>
              </div>
            )}
          </div>
          <div className="flex justify-end gap-2 px-6 py-4 border-t border-border-light">
            <button
              type="button"
              onClick={() => setConfirmOpen(false)}
              className={BUTTON_SECONDARY}
            >
              {t("common.cancel")}
            </button>
            <button
              type="button"
              onClick={handleConfirmUpdate}
              className="flex items-center gap-1.5 px-4 py-2 text-small font-medium bg-error text-on-status rounded-sm hover:bg-error/80 transition-colors cursor-pointer"
            >
              <ArrowUpCircle size={14} />
              {t("update.confirmAction")}
            </button>
          </div>
        </Modal>
      )}
    </>
  );
}
