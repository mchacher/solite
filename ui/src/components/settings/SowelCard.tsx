// Solite's own (spec 064, D91; spec 100, D125): the link with Sowel. Not attached, the admin asks
// for a pairing code (6 digits, 5 minutes) and types it in Sowel with the page's address; attached,
// the card names the Sowel and offers the detach, which revokes its token. Sowel's `card` and tokens, the Modal of the other cards.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { askPairingCode } from "../../api";
import { formErrorText } from "../../lib/form-error";
import { useSowel } from "../../store/useSowel";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, Modal } from "../ui/Modal";

/** While a code is shown, the box is asked this often whether Sowel used it. */
const POLL_MS = 3000;

export function SowelCard() {
  const { t } = useTranslation();
  const link = useSowel((s) => s.link);
  const [code, setCode] = useState<{ code: string; endsAt: number } | null>(null);
  const [now, setNow] = useState(() => Date.now());
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void useSowel.getState().fetch();
  }, []);

  // A code on screen: the clock ticks, and the link is read again until Sowel has used it.
  useEffect(() => {
    if (!code) return;
    const tick = setInterval(() => setNow(Date.now()), 1000);
    const poll = setInterval(() => void useSowel.getState().fetch(), POLL_MS);
    return () => {
      clearInterval(tick);
      clearInterval(poll);
    };
  }, [code]);

  useEffect(() => {
    if (link?.attached) setCode(null);
  }, [link?.attached]);

  const ask = async () => {
    setBusy(true);
    setError(null);
    try {
      const answer = await askPairingCode();
      setNow(Date.now());
      setCode({ code: answer.code, endsAt: Date.parse(answer.expiresAt) });
    } catch (err) {
      setError(formErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const detach = async () => {
    setConfirming(false);
    setBusy(true);
    setError(null);
    try {
      await useSowel.getState().detach();
    } catch (err) {
      setError(formErrorText(err, t));
    } finally {
      setBusy(false);
    }
  };

  const left = code ? Math.max(0, Math.ceil((code.endsAt - now) / 1000)) : 0;
  const minutes = Math.floor(left / 60);
  const seconds = String(left % 60).padStart(2, "0");

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("sowel.title")}</h2>
      {link?.attached ? (
        <>
          <p className="text-caption text-text-tertiary mb-4">{t("sowel.attachedDescription")}</p>
          <p className="text-body text-text mb-1">
            {t("sowel.attachedTo", { name: link.name ?? "Sowel" })}
          </p>
          {link.url && <p className="text-small text-text-secondary mb-1">{link.url}</p>}
          {link.attachedAt && (
            <p className="text-small text-text-secondary mb-4">
              {t("sowel.since", { date: new Date(link.attachedAt).toLocaleString() })}
            </p>
          )}
          <button
            type="button"
            disabled={busy}
            onClick={() => setConfirming(true)}
            className={BUTTON_SECONDARY}
          >
            {t("sowel.detach")}
          </button>
        </>
      ) : (
        <>
          <p className="text-caption text-text-tertiary mb-4">{t("sowel.description")}</p>
          {code && left > 0 && (
            <div className="mb-4">
              <p
                aria-label={t("sowel.code")}
                className="text-display font-semibold text-text tracking-[0.3em]"
              >
                {code.code}
              </p>
              <p className="text-small text-text-secondary">
                {t("sowel.codeLeft", { time: `${minutes}:${seconds}` })}
              </p>
              <p className="text-small text-text-secondary mt-2">{t("sowel.address")}</p>
              <p className="text-body text-text select-all">{window.location.origin}</p>
            </div>
          )}
          {code && left === 0 && (
            <p className="text-small text-text-secondary mb-4">{t("sowel.codeEnded")}</p>
          )}
          <button type="button" disabled={busy} onClick={ask} className={BUTTON_PRIMARY}>
            {code ? t("sowel.newCode") : t("sowel.attach")}
          </button>
        </>
      )}
      {error && <p className="text-small text-error mt-3">{error}</p>}
      {confirming && (
        <Modal title={t("sowel.detachTitle")} onClose={() => setConfirming(false)}>
          <div className="px-6 py-4">
            <p className="text-body text-text-secondary">{t("sowel.detachConfirm")}</p>
          </div>
          <div className="flex justify-end gap-2 px-6 py-4 border-t border-border-light">
            <button type="button" onClick={() => setConfirming(false)} className={BUTTON_SECONDARY}>
              {t("common.cancel")}
            </button>
            <button type="button" onClick={detach} className={BUTTON_PRIMARY}>
              {t("sowel.detachAction")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
