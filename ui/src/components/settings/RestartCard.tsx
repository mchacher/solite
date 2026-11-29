// The Restart card (Version page, spec 073, R2) and the Factory reset card (Backup page, in its danger
// style): the Restart button of spec 043 (D79) with its confirmation, and the Factory reset button of
// spec 029 (R9.7) with its own, formerly two parts of one card (spec 068, R2.6). Restart is
// Sowel's route (Sowel's `triggerSystemRestart` calls it to restart its container); its 200 opens
// the update overlay, which waits for the box and reloads the page. Sowel's `card` and tokens.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { restartBox } from "../../api";
import { formErrorText, serverErrorText } from "../../lib/form-error";
import { useAuth } from "../../store/useAuth";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, Modal } from "../ui/Modal";

/** The danger style of the Factory reset (Sowel's `error` token). */
const BUTTON_DANGER =
  "px-4 py-2 text-small font-medium text-error border border-error/30 rounded-sm hover:bg-error/10 transition-colors cursor-pointer disabled:opacity-50";

type Phase = "idle" | "confirming" | "restarting";

export function RestartCard() {
  const { t } = useTranslation();
  const [phase, setPhase] = useState<Phase>("idle");
  const [error, setError] = useState<string | null>(null);

  const restart = async () => {
    setPhase("restarting");
    setError(null);
    try {
      await restartBox();
    } catch (err) {
      // The server's own text (409: an update, a backup or a probation; 501: the Mac's host).
      setError(serverErrorText(err, t));
      setPhase("idle");
      return;
    }
    // The box accepted: the overlay waits for it and reloads the page.
    useUpdateEvents.getState().begin("restart");
    setPhase("idle");
  };

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("settings.restart")}</h2>
      <p className="text-caption text-text-tertiary mb-3">{t("settings.restartDescription")}</p>
      <button
        type="button"
        disabled={phase === "restarting"}
        onClick={() => setPhase("confirming")}
        className={BUTTON_SECONDARY}
      >
        {t("settings.restart")}
      </button>
      {error && <p className="text-small text-error mt-3">{error}</p>}
      {phase === "confirming" && (
        <Modal title={t("settings.restartConfirmTitle")} onClose={() => setPhase("idle")}>
          <div className="px-6 py-4">
            <p className="text-body text-text-secondary">{t("settings.restartConfirm")}</p>
          </div>
          <div className="flex justify-end gap-2 px-6 py-4 border-t border-border-light">
            <button type="button" onClick={() => setPhase("idle")} className={BUTTON_SECONDARY}>
              {t("common.cancel")}
            </button>
            <button type="button" onClick={restart} className={BUTTON_PRIMARY}>
              {t("settings.restartAction")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}

/** Solite's own (spec 029, R9.7): erases the home and the password; the host may ask for the box's button. */
export function FactoryResetCard() {
  const { t } = useTranslation();
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reset = async () => {
    setConfirming(false);
    setBusy(true);
    setError(null);
    try {
      // Success: the store clears the tokens and the App shows the first-start screen.
      await useAuth.getState().factoryReset();
    } catch (err) {
      setError(formErrorText(err, t));
      setBusy(false);
    }
  };

  return (
    <section className="card p-5 border-error/30">
      <h2 className="text-body font-semibold text-error mb-1">{t("settings.factoryReset")}</h2>
      <p className="text-caption text-text-tertiary mb-3">
        {t("settings.factoryResetDescription")}
      </p>
      <button
        type="button"
        disabled={busy}
        onClick={() => setConfirming(true)}
        className={BUTTON_DANGER}
      >
        {t("settings.factoryReset")}
      </button>
      {error && <p className="text-small text-error mt-3">{error}</p>}
      {confirming && (
        <Modal title={t("settings.factoryResetConfirmTitle")} onClose={() => setConfirming(false)}>
          <div className="px-6 py-4">
            <p className="text-body text-text-secondary">{t("settings.factoryResetConfirm")}</p>
          </div>
          <div className="flex justify-end gap-2 px-6 py-4 border-t border-border-light">
            <button type="button" onClick={() => setConfirming(false)} className={BUTTON_SECONDARY}>
              {t("common.cancel")}
            </button>
            <button type="button" onClick={reset} className={BUTTON_PRIMARY}>
              {t("settings.factoryResetAction")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
