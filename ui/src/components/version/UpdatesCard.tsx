// The Updates card (Version page, spec 073, R2; spec 068, R3): what the box has and Sowel's version
// card does not. The version, the check and the update are the badge's and the overlay's.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getSettings, installUpdate, saveSettings, type Settings } from "../../api";
import { ApiError } from "../../api/client";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { formErrorText, serverErrorText } from "../../lib/form-error";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, FIELD_LABEL } from "../ui/Modal";

const INPUT =
  "w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text placeholder:text-text-tertiary focus:outline-none focus:border-primary";

export function UpdatesCard() {
  const { t } = useTranslation();
  const [settings, setSettings] = useState<Settings>({});
  const [manifest, setManifest] = useState("");
  const [settingsError, setSettingsError] = useState<string | null>(null);
  const [file, setFile] = useState<File | null>(null);
  const [uploading, setUploading] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    getSettings()
      .then((all) => {
        if (!alive) return;
        setSettings(all);
        setManifest(all["update.manifestUrl"] ?? "");
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, []);

  const saveSetting = async (changes: Settings) => {
    setSettingsError(null);
    try {
      await saveSettings(changes);
      setSettings((s) => ({ ...s, ...changes }));
    } catch (err) {
      setSettingsError(serverErrorText(err, t));
    }
  };

  const install = async () => {
    if (!file) return;
    setUploading(true);
    setMessage(null);
    // The overlay opens at the start of the upload: the box restarts after it.
    useUpdateEvents.getState().begin("update");
    try {
      await installUpdate(file);
    } catch (err) {
      if (err instanceof ApiError && err.fromServer && err.status >= 400) {
        if (err.status === 500) {
          useUpdateEvents.getState().setFailure({ message: err.message, operation: "update" });
          return;
        }
        useUpdateEvents.getState().abort();
        setMessage(formErrorText(err, t));
      }
      // A lost connection: the box may be restarting, the overlay's polling decides.
    } finally {
      setUploading(false);
    }
  };

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("settings.update")}</h2>
      <p className="text-caption text-text-tertiary mb-4">{t("settings.updateDescription")}</p>
      <label className="flex items-center gap-2 text-small text-text">
        <input
          type="checkbox"
          checked={settings["update.autoCheck"] !== "false"}
          onChange={(e) =>
            void saveSetting({
              "update.autoCheck": (e.currentTarget as HTMLInputElement).checked ? "true" : "false",
            })
          }
        />
        {t("settings.updateAutoCheck")}
      </label>
      <details className="mt-3">
        <summary className="text-small text-text-secondary cursor-pointer">
          {t("settings.updateAdvanced")}
        </summary>
        <div className="mt-2">
          <label htmlFor="update-manifest-url" className={FIELD_LABEL}>
            {t("settings.updateManifestUrl")}
          </label>
          <div className="flex gap-2">
            <input
              id="update-manifest-url"
              type="url"
              value={manifest}
              placeholder="https://github.com/mchacher/solite/releases/latest/download/manifest.json"
              className={INPUT}
              onInput={(e) => setManifest((e.currentTarget as HTMLInputElement).value)}
            />
            <button
              type="button"
              aria-label={t("settings.updateManifestSave")}
              disabled={manifest === (settings["update.manifestUrl"] ?? "")}
              onClick={() => void saveSetting({ "update.manifestUrl": manifest.trim() })}
              className={BUTTON_PRIMARY}
            >
              {t("common.save")}
            </button>
          </div>
          <p className="text-caption text-text-tertiary mt-1">{t("settings.updateManifestHelp")}</p>
        </div>
      </details>
      {settingsError && <p className="text-small text-error mt-3">{settingsError}</p>}
      <h3 className="text-small font-semibold text-text mt-5 mb-2">
        {t("settings.updateFileHeading")}
      </h3>
      <div className="flex flex-wrap items-center gap-2">
        <input
          type="file"
          accept=".sup"
          aria-label={t("settings.updateFile")}
          disabled={uploading}
          className="text-small text-text-secondary"
          onChange={(e) => setFile((e.currentTarget as HTMLInputElement).files?.[0] ?? null)}
        />
        <button
          type="button"
          disabled={!file || uploading}
          onClick={install}
          className={BUTTON_SECONDARY}
        >
          {uploading ? t("settings.updateInstalling") : t("settings.updateInstall")}
        </button>
      </div>
      {message && <p className="text-small text-error mt-3">{message}</p>}
    </section>
  );
}
