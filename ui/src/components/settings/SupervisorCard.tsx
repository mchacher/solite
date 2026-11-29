// The Health card (titled Supervisor before spec 068; spec 065): `GET /system/supervisor` (spec 036, D58), shown as the Resources
// card shows its figures. Solite's own (Sowel has no such card): Sowel's `card` and tokens. The mode
// first (a safe mode is the one thing to act on), then why the box last started, its last incident
// and its restarts.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getSupervisor, type Supervisor } from "../../api";
import { formErrorText } from "../../lib/form-error";

export function SupervisorCard() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<Supervisor | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    getSupervisor().then(
      (s) => alive && setStatus(s),
      (err: unknown) => alive && setError(formErrorText(err, t)),
    );
    return () => {
      alive = false;
    };
  }, []);

  const safe = status !== null && status.mode !== "normal";

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("supervisor.title")}</h2>
      <p className="text-caption text-text-tertiary mb-4">{t("supervisor.description")}</p>
      {error && <p className="text-small text-error">{error}</p>}
      {status && (
        <dl className="text-small space-y-1">
          <div className="flex justify-between gap-2">
            <dt className="text-text-secondary">{t("supervisor.mode")}</dt>
            <dd data-testid="supervisor-mode" className={safe ? "text-error" : "text-text"}>
              {t(`supervisor.mode.${status.mode}`)}
            </dd>
          </div>
          <div className="flex justify-between gap-2">
            <dt className="text-text-secondary">{t("supervisor.bootCause")}</dt>
            <dd data-testid="supervisor-boot" className="text-text">
              {t(`supervisor.reason.${status.bootCause}`, { defaultValue: status.bootCause })}
            </dd>
          </div>
          <div className="flex justify-between gap-2">
            <dt className="text-text-secondary">{t("supervisor.lastIncident")}</dt>
            <dd data-testid="supervisor-incident" className="text-text">
              {status.lastIncident === null
                ? t("supervisor.none")
                : t(`supervisor.reason.${status.lastIncident}`, {
                    defaultValue: status.lastIncident,
                  })}
            </dd>
          </div>
          <div className="flex justify-between gap-2">
            <dt className="text-text-secondary">{t("supervisor.restarts")}</dt>
            <dd data-testid="supervisor-restarts" className="text-text">
              {t("supervisor.restartsValue", {
                hour: status.restartsLastHour,
                day: status.restartsLastDay,
              })}
            </dd>
          </div>
        </dl>
      )}
      {safe && (
        <p data-testid="supervisor-safe" className="text-small text-error mt-3">
          {t("supervisor.safeHelp")}
        </p>
      )}
    </section>
  );
}
