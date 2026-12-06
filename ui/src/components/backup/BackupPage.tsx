// The Backup page (spec 068, R6): the former Backup card of Settings on its own page, as Sowel's
// `/backup` (Sowel ui/src/pages/BackupPage.tsx: its `TOP_LEVEL_H1` title, `backup.title`). The
// card's content and behaviour are Solite's own (spec 035, D56): a password, an encrypted file, a
// restore at the box's restart.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { exportBackup, restoreBackup } from "../../api";
import { ApiError } from "../../api/client";
import { formErrorText } from "../../lib/form-error";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { FactoryResetCard } from "../settings/RestartCard";
import { BUTTON_SECONDARY, FIELD_LABEL, Modal } from "../ui/Modal";

/** The backup password's length, in characters, as the host checks it (spec 035, R1). */
const BACKUP_PASSWORD_MIN = 8;
const BACKUP_PASSWORD_MAX = 128;

const INPUT =
  "w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text placeholder:text-text-tertiary focus:outline-none focus:border-primary";

/**
 * The text a backup call shows (spec 035, R10): the server's own words for a 5xx (`Busy saving, try
 * again`, `Restore failed: <reason>`), which the generic text would hide.
 */
function backupErrorText(err: unknown, t: TFunction): string {
  if (err instanceof ApiError && err.fromServer && err.status >= 500 && err.message) {
    return err.message;
  }
  return formErrorText(err, t);
}

export function BackupPage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} mb-3 lg:mb-5`}>{t("backup.title")}</h1>
      <div className="space-y-6 max-w-xl">
        <BackupSection />
        <FactoryResetCard />
      </div>
    </div>
  );
}

/** `YYYY-MM-DD`, the local date, for the name of the exported file. */
function today(): string {
  const d = new Date();
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** Spec 035, R10: the full backup, exported with a password and restored with it. */
function BackupSection() {
  const { t } = useTranslation();
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [exporting, setExporting] = useState(false);
  const [exportMessage, setExportMessage] = useState<string | null>(null);
  const [file, setFile] = useState<File | null>(null);
  const [restorePassword, setRestorePassword] = useState("");
  const [wifi, setWifi] = useState(false);
  const [accounts, setAccounts] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [restoreMessage, setRestoreMessage] = useState<{ text: string; error: boolean } | null>(
    null,
  );

  const length = [...password].length;
  const reason =
    length < BACKUP_PASSWORD_MIN
      ? t("auth.passwordTooShort")
      : length > BACKUP_PASSWORD_MAX
        ? t("auth.passwordTooLong")
        : password !== confirm
          ? t("auth.passwordMismatch")
          : null;

  const doExport = async () => {
    setExporting(true);
    setExportMessage(null);
    try {
      const blob = await exportBackup(password);
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = `solite-backup-${today()}.slb`;
      // In the page while clicked, and revoked later: Safari may abort a download otherwise.
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      setPassword("");
      setConfirm("");
    } catch (err) {
      setExportMessage(backupErrorText(err, t));
    } finally {
      setExporting(false);
    }
  };

  const doRestore = async () => {
    if (!file) return;
    setConfirming(false);
    setRestoring(true);
    setRestoreMessage(null);
    try {
      const r = await restoreBackup(file, restorePassword, wifi, accounts);
      setRestoreMessage({ text: r.message, error: false });
      setRestorePassword("");
    } catch (err) {
      setRestoreMessage({ text: backupErrorText(err, t), error: true });
    } finally {
      setRestoring(false);
    }
  };

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("settings.backup")}</h2>
      <p className="text-caption text-text-tertiary mb-4">{t("settings.backupDescription")}</p>

      <h3 className="text-small font-semibold text-text mb-2">{t("settings.backupExport")}</h3>
      <div className="grid gap-3 sm:grid-cols-2 mb-2">
        <div>
          <label htmlFor="backup-password" className={FIELD_LABEL}>
            {t("settings.backupPassword")}
          </label>
          <input
            id="backup-password"
            type="password"
            autoComplete="new-password"
            value={password}
            disabled={exporting}
            className={INPUT}
            onInput={(e) => setPassword((e.currentTarget as HTMLInputElement).value)}
          />
        </div>
        <div>
          <label htmlFor="backup-confirm" className={FIELD_LABEL}>
            {t("settings.backupPasswordConfirm")}
          </label>
          <input
            id="backup-confirm"
            type="password"
            autoComplete="new-password"
            value={confirm}
            disabled={exporting}
            className={INPUT}
            onInput={(e) => setConfirm((e.currentTarget as HTMLInputElement).value)}
          />
        </div>
      </div>
      <p className="text-caption text-text-tertiary mb-2">{t("settings.backupPasswordHint")}</p>
      <button
        type="button"
        disabled={reason !== null || exporting}
        onClick={doExport}
        className={BUTTON_SECONDARY}
      >
        {exporting ? t("settings.backupExporting") : t("settings.export")}
      </button>
      {reason !== null && (password !== "" || confirm !== "") && (
        <p className="text-small text-text-secondary mt-2">{reason}</p>
      )}
      {exportMessage && (
        <div className="mt-3 p-3 bg-error/10 border border-error/30 rounded-sm">
          <p className="text-small text-error">{exportMessage}</p>
        </div>
      )}

      <h3 className="text-small font-semibold text-text mt-6 mb-2">
        {t("settings.backupRestore")}
      </h3>
      <div className="grid gap-3 sm:grid-cols-2 mb-3">
        <div>
          <label htmlFor="backup-file" className={FIELD_LABEL}>
            {t("settings.backupFile")}
          </label>
          <input
            id="backup-file"
            type="file"
            accept=".slb"
            disabled={restoring}
            className="text-small text-text-secondary"
            onChange={(e) => setFile((e.currentTarget as HTMLInputElement).files?.[0] ?? null)}
          />
        </div>
        <div>
          <label htmlFor="backup-restore-password" className={FIELD_LABEL}>
            {t("settings.backupRestorePassword")}
          </label>
          <input
            id="backup-restore-password"
            type="password"
            autoComplete="off"
            value={restorePassword}
            disabled={restoring}
            className={INPUT}
            onInput={(e) => setRestorePassword((e.currentTarget as HTMLInputElement).value)}
          />
        </div>
      </div>
      <label className="flex items-center gap-2 text-small text-text mb-3">
        <input
          type="checkbox"
          checked={wifi}
          disabled={restoring}
          onChange={(e) => setWifi((e.currentTarget as HTMLInputElement).checked)}
        />
        {t("settings.backupWifi")}
      </label>
      <label className="flex items-center gap-2 text-small text-text mb-3">
        <input
          type="checkbox"
          checked={accounts}
          disabled={restoring}
          onChange={(e) => setAccounts((e.currentTarget as HTMLInputElement).checked)}
        />
        {t("settings.backupAccounts")}
      </label>
      <button
        type="button"
        disabled={!file || restorePassword === "" || restoring}
        onClick={() => setConfirming(true)}
        className={BUTTON_SECONDARY}
      >
        {restoring ? t("settings.backupRestoring") : t("settings.backupRestoreAction")}
      </button>
      {restoreMessage && (
        <div
          className={`mt-3 p-3 rounded-sm border ${restoreMessage.error ? "bg-error/10 border-error/30" : "bg-success/10 border-success/30"}`}
        >
          <p className={`text-small ${restoreMessage.error ? "text-error" : "text-success"}`}>
            {restoreMessage.text}
          </p>
        </div>
      )}
      {confirming && (
        <Modal title={t("settings.backupConfirmTitle")} onClose={() => setConfirming(false)}>
          <div className="px-6 py-4">
            <p className="text-body text-text-secondary">{t("settings.backupConfirm")}</p>
            {!accounts && (
              <p className="text-body text-text-secondary mt-2">
                {t("settings.backupConfirmKept")}
              </p>
            )}
            {wifi && (
              <p className="text-body text-text-secondary mt-2">
                {t("settings.backupConfirmWifi")}
              </p>
            )}
            {accounts && (
              <p className="text-body text-text-secondary mt-2">
                {t("settings.backupConfirmAccounts")}
              </p>
            )}
          </div>
          <div className="flex justify-end gap-2 px-6 py-4 border-t border-border-light">
            <button type="button" onClick={() => setConfirming(false)} className={BUTTON_SECONDARY}>
              {t("common.cancel")}
            </button>
            <button
              type="button"
              onClick={doRestore}
              className="px-4 py-2 text-small font-medium bg-error text-on-status rounded-sm hover:bg-error/80 transition-colors cursor-pointer"
            >
              {t("settings.backupRestoreAction")}
            </button>
          </div>
        </Modal>
      )}
    </section>
  );
}
