// Solite's own (spec 064, D91; spec 100, D125; spec 103): the link with Sowel. Not attached, the
// admin asks for a pairing code (6 digits, 5 minutes) and types it in Sowel with the box's IPv4
// address and name, each with a Copy button; attached, the card names the Sowel, says whether it
// is connected now and offers the detach, which revokes its token. Sowel's tokens and the Modal of
// the other cards.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Home } from "lucide-react";
import { askPairingCode } from "../../api";
import { copyText } from "../../lib/copy";
import { formErrorText } from "../../lib/form-error";
import { useSowel } from "../../store/useSowel";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, Modal } from "../ui/Modal";

/** While a code is shown, the box is asked this often whether Sowel used it. */
const POLL_MS = 3000;
/** While attached and the page visible, the box is asked this often whether Sowel is connected. */
const CONNECTED_POLL_MS = 10_000;
/** A pairing code lives 5 minutes (the bar is full then). */
const CODE_SECONDS = 300;
/** Under this many seconds left, the bar turns to the warning colour. */
const LOW_SECONDS = 60;
/** The Copy button reads "Copied" this long. */
const COPIED_MS = 1500;

const PILL =
  "inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-caption font-semibold";
const PILL_NEUTRAL = `${PILL} bg-primary-light text-text-secondary`;
const PILL_WAITING = `${PILL} bg-warning/10 text-warning-ink`;
const PILL_OK = `${PILL} bg-success/10 text-success`;
const BUTTON_DANGER =
  "px-4 py-2 text-small font-medium text-error bg-surface border border-error/30 rounded-sm hover:bg-error/10 transition-colors cursor-pointer disabled:opacity-50";
const BUTTON_DANGER_FILL =
  "px-4 py-2 text-small font-medium text-on-status bg-error rounded-sm hover:opacity-90 transition-opacity duration-150 disabled:opacity-50";
const COPY_BUTTON =
  "shrink-0 px-2.5 py-1 text-caption font-semibold border rounded-sm cursor-pointer transition-colors duration-150";
const VALUE_BOX =
  "flex items-center gap-2 border border-border rounded-md bg-background py-2 pl-3 pr-2 min-w-0";

/** A value to type in Sowel, with its Copy button. */
function CopyField({
  label,
  value,
  big = false,
  hint,
}: {
  label: string;
  value: string;
  big?: boolean;
  hint?: string;
}) {
  const { t } = useTranslation();
  const shown = useRef<HTMLElement>(null);
  const [copied, setCopied] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  const copy = async () => {
    if (!shown.current || !(await copyText(value, shown.current))) return;
    setCopied(true);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setCopied(false), COPIED_MS);
  };

  return (
    <div>
      <p className="text-small text-text-secondary mb-1">{label}</p>
      <div className={VALUE_BOX}>
        <code
          ref={shown}
          aria-label={label}
          className={`font-mono flex-1 min-w-0 break-all select-all text-text ${
            big ? "text-display font-semibold tracking-[0.18em]" : "text-body font-medium"
          }`}
        >
          {value}
        </code>
        <button
          type="button"
          onClick={copy}
          className={`${COPY_BUTTON} ${
            copied
              ? "text-success border-success"
              : "text-text-secondary border-border hover:bg-border-light"
          }`}
        >
          {copied ? t("sowel.copied") : t("sowel.copy")}
        </button>
      </div>
      {hint && <p className="text-caption text-text-tertiary mt-1">{hint}</p>}
    </div>
  );
}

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

  // Attached: whether Sowel is connected is read again every 10 s while the page is visible, and
  // at once when it becomes visible again. An attach or a detach still arrives through the live
  // event `system.sowel.changed`.
  const attached = link?.attached === true;
  useEffect(() => {
    if (!attached) return;
    const refresh = () => {
      if (!document.hidden) void useSowel.getState().fetch();
    };
    const poll = setInterval(refresh, CONNECTED_POLL_MS);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(poll);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [attached]);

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
  const percent = Math.min(100, (left * 100) / CODE_SECONDS);
  const low = left < LOW_SECONDS;
  const showing = code !== null && left > 0;
  const ended = code !== null && left === 0;
  const url = link?.url && /^https?:\/\//i.test(link.url) ? link.url : null;

  const pill = attached ? (
    <span className={PILL_OK}>
      <span aria-hidden="true" className="w-2 h-2 rounded-full bg-current" />
      {t("sowel.attached")}
    </span>
  ) : showing ? (
    <span className={PILL_WAITING}>
      <span aria-hidden="true" className="w-2 h-2 rounded-full bg-current" />
      {t("sowel.waiting")}
    </span>
  ) : (
    <span className={PILL_NEUTRAL}>{t("sowel.notAttached")}</span>
  );

  return (
    <section className="card p-5">
      <div className="flex items-center justify-between gap-3 mb-3">
        <h2 className="text-body font-semibold text-text">{t("sowel.title")}</h2>
        {pill}
      </div>
      {attached ? (
        <>
          <div className="flex items-center gap-3 mb-4">
            <div className="w-10 h-10 rounded-md bg-primary-light text-primary grid place-items-center shrink-0">
              <Home size={20} aria-hidden="true" />
            </div>
            <div className="min-w-0">
              <p className="text-body font-semibold text-text">{link?.name ?? "Sowel"}</p>
              <p className="text-caption text-text-tertiary">{t("sowel.attachedDescription")}</p>
            </div>
          </div>
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 text-small mb-4">
            <dt className="text-text-tertiary">{t("sowel.connection")}</dt>
            <dd>
              {link?.connected ? (
                <span className={`${PILL_OK} !py-0`}>
                  <span aria-hidden="true" className="w-2 h-2 rounded-full bg-current" />
                  {t("sowel.connected")}
                </span>
              ) : (
                <span className={`${PILL_WAITING} !py-0`}>
                  <span aria-hidden="true" className="w-2 h-2 rounded-full bg-current" />
                  {t("sowel.notConnected")}
                </span>
              )}
            </dd>
            {link?.url && (
              <>
                <dt className="text-text-tertiary">{t("sowel.sowelAddress")}</dt>
                <dd className="min-w-0 break-all">
                  {url ? (
                    <a
                      href={url}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="text-primary hover:underline"
                    >
                      {link.url}
                    </a>
                  ) : (
                    <span className="text-text">{link.url}</span>
                  )}
                </dd>
              </>
            )}
            {link?.attachedAt && (
              <>
                <dt className="text-text-tertiary">{t("sowel.since")}</dt>
                <dd className="text-text">{new Date(link.attachedAt).toLocaleString()}</dd>
              </>
            )}
          </dl>
          <div className="border-t border-border-light pt-4">
            <button
              type="button"
              disabled={busy}
              onClick={() => setConfirming(true)}
              className={BUTTON_DANGER}
            >
              {t("sowel.detach")}
            </button>
          </div>
        </>
      ) : (
        <>
          {!code && (
            <p className="text-caption text-text-tertiary mb-4">{t("sowel.description")}</p>
          )}
          {showing && (
            <div className="space-y-4">
              <p className="text-caption text-text-tertiary">{t("sowel.typeIn")}</p>
              <CopyField
                label={t("sowel.address")}
                value={link?.boxAddress ?? window.location.origin}
                hint={link?.boxName ? t("sowel.byName", { name: link.boxName }) : undefined}
              />
              <CopyField label={t("sowel.code")} value={code.code} big />
              <div>
                <div
                  role="progressbar"
                  aria-label={t("sowel.expiresIn", { time: `${minutes}:${seconds}` })}
                  aria-valuenow={Math.round(percent)}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  className="h-1 rounded-full bg-border-light overflow-hidden mb-1.5"
                >
                  <div
                    data-testid="sowel-code-bar"
                    className={`h-full ${low ? "bg-warning" : "bg-primary"}`}
                    style={{ width: `${percent}%` }}
                  />
                </div>
                <div className="flex items-center justify-between text-caption text-text-tertiary tabular-nums">
                  <span>{t("sowel.expiresIn", { time: `${minutes}:${seconds}` })}</span>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={ask}
                    className="text-primary hover:underline cursor-pointer disabled:opacity-50"
                  >
                    {t("sowel.newCode")}
                  </button>
                </div>
              </div>
            </div>
          )}
          {ended && <p className="text-small text-text-secondary mb-4">{t("sowel.codeEnded")}</p>}
          {!showing && (
            <button type="button" disabled={busy} onClick={ask} className={BUTTON_PRIMARY}>
              {code ? t("sowel.newCode") : t("sowel.attach")}
            </button>
          )}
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
            <button type="button" onClick={detach} className={BUTTON_DANGER_FILL}>
              {t("sowel.detachAction")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
