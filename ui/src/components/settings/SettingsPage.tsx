// Ported from Sowel ui/src/pages/SettingsPage.tsx (Sowel commit ac08a331), spec 068: the title with
// the version badge, the tab bar (`?tab=`, scrolled to the open tab on a phone) and the tab's cards,
// cut to two tabs (General, System). `HomeSettingsSection` is Sowel's Home card (spec 026). Changes:
// the time zone is a select over `GET /api/v1/settings/timezones` (D41) in place of Sowel's
// read-only source line; no restart toast (the box applies a new location at once); a "Today" line
// from the root zone's aggregation. The Updates card holds what the box has and Sowel's header does
// not: the daily check, the manifest address and the signed `.sup` file (spec 032, R9).
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { getSettings, getTimezones, installUpdate, saveSettings, type Settings } from "../../api";
import { ApiError } from "../../api/client";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { useZoneAggregation } from "../../store/useZoneAggregation";
import { useHomeSettings } from "../../store/useHomeSettings";
import { useTimezone } from "../../store/useTimezone";
import { ROOT_ZONE_ID } from "../../zones";
import { formErrorText, serverErrorText } from "../../lib/form-error";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { initialSettingsTab, revealScrollLeft, type SettingsTab } from "../../lib/settings-tab";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, FIELD_LABEL } from "../ui/Modal";
import { ResourcesCard } from "./ResourcesCard";
import { RestartCard } from "./RestartCard";
import { SowelCard } from "./SowelCard";
import { SupervisorCard } from "./SupervisorCard";
import { VersionBadge } from "./VersionBadge";

const INPUT =
  "w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text placeholder:text-text-tertiary focus:outline-none focus:border-primary";

interface Form {
  homeName: string;
  latitude: string;
  longitude: string;
  sunriseOffset: string;
  sunsetOffset: string;
  timezone: string;
}

const EMPTY: Form = {
  homeName: "",
  latitude: "",
  longitude: "",
  sunriseOffset: "30",
  sunsetOffset: "45",
  timezone: "UTC",
};

function formOf(all: Record<string, string>): Form {
  return {
    homeName: all["home.name"] ?? "",
    latitude: (all["home.latitude"] ?? "").replace(",", "."),
    longitude: (all["home.longitude"] ?? "").replace(",", "."),
    sunriseOffset: all["home.sunriseOffset"] ?? "30",
    sunsetOffset: all["home.sunsetOffset"] ?? "45",
    timezone: all["home.timezone"] ?? "UTC",
  };
}

/** The `?tab=` of the page's hash (`#/settings?tab=system`), `null` when there is none. */
function tabParam(): string | null {
  const query = window.location.hash.split("?")[1];
  return query === undefined ? null : new URLSearchParams(query).get("tab");
}

export function SettingsPage() {
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState<SettingsTab>(() => initialSettingsTab(tabParam()));
  // The tab follows the hash: the top bar's update pill opens System from Settings too. A click
  // changes the tab and does not write the URL (as Sowel's).
  useEffect(() => {
    const onHash = () => setActiveTab(initialSettingsTab(tabParam()));
    window.addEventListener("hashchange", onHash);
    return () => window.removeEventListener("hashchange", onHash);
  }, []);

  // On a phone the bar may overflow: scroll the bar (and only the bar) to the open tab.
  const tabBarRef = useRef<HTMLDivElement>(null);
  const activeTabRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const bar = tabBarRef.current;
    const tab = activeTabRef.current;
    if (!bar || !tab) return;
    const pad = parseFloat(getComputedStyle(bar).paddingRight) || 0;
    const next = revealScrollLeft(
      bar.scrollLeft,
      bar.clientWidth,
      tab.offsetLeft,
      tab.offsetWidth,
      pad,
    );
    if (next !== null) bar.scrollLeft = next;
  }, [activeTab]);

  const tabs: { id: SettingsTab; label: string }[] = [
    { id: "general", label: t("settings.tabs.general") },
    { id: "system", label: t("settings.tabs.system") },
  ];

  return (
    <div>
      <div className="flex flex-wrap items-center justify-between mb-3 lg:mb-5">
        <h1 className={`${TOP_LEVEL_H1} text-display font-semibold text-text`}>
          {t("settings.title")}
        </h1>
        <VersionBadge />
      </div>

      <div className="-mx-4 md:-mx-6 sm:mx-0 mb-6 border-b border-border">
        <div
          role="tablist"
          ref={tabBarRef}
          className="relative -mb-px flex items-center gap-1 px-4 sm:px-0 overflow-x-auto whitespace-nowrap [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          {tabs.map((tab) => (
            <button
              key={tab.id}
              ref={activeTab === tab.id ? activeTabRef : undefined}
              type="button"
              role="tab"
              aria-selected={activeTab === tab.id}
              onClick={() => setActiveTab(tab.id)}
              className={`
              shrink-0 px-3 py-2 text-small font-medium transition-colors duration-150
              border-b-2 cursor-pointer
              ${
                activeTab === tab.id
                  ? "border-primary text-primary"
                  : "border-transparent text-text-tertiary hover:text-text-secondary hover:border-border"
              }
            `}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>

      <div className="max-w-[720px]">
        {activeTab === "general" && (
          <div className="space-y-6">
            <HomeSettingsSection />
            <SowelCard />
          </div>
        )}
        {activeTab === "system" && (
          <div className="space-y-6">
            <ResourcesCard />
            <SupervisorCard />
            <UpdatesCard />
            <RestartCard />
          </div>
        )}
      </div>
    </div>
  );
}

function HomeSettingsSection() {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<Form>(EMPTY);
  const [initial, setInitial] = useState<Form>(EMPTY);
  const [timezones, setTimezones] = useState<string[]>(["UTC"]);
  const root = useZoneAggregation((s) => s.data[ROOT_ZONE_ID]);

  // Read again after an import (the page below dispatches this event).
  const load = () =>
    Promise.all([getSettings(), getTimezones()])
      .then(([all, zones]) => {
        const next = formOf(all);
        setTimezones(zones);
        setForm(next);
        setInitial(next);
        setError(null);
      })
      .catch((err) => setError(formErrorText(err, t)))
      .finally(() => setLoading(false));

  useEffect(() => {
    void load();
  }, []);

  const set = (key: keyof Form, value: string) => setForm((f) => ({ ...f, [key]: value }));
  const dirty = (Object.keys(form) as (keyof Form)[]).some((k) => form[k] !== initial[k]);

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      await saveSettings({
        "home.name": form.homeName,
        "home.latitude": form.latitude,
        "home.longitude": form.longitude,
        "home.sunriseOffset": form.sunriseOffset,
        "home.sunsetOffset": form.sunsetOffset,
        "home.timezone": form.timezone,
      });
      setInitial(form);
      void useZoneAggregation.getState().fetchAggregation();
      // The top bar shows the name, the location hint and the home's time: read them again.
      void useHomeSettings.getState().fetch();
      void useTimezone.getState().fetch();
    } catch (err) {
      setError(formErrorText(err, t));
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <section className="card p-5">
        <h2 className="text-body font-semibold text-text mb-4">{t("settings.home")}</h2>
        <Loader2 size={16} className="animate-spin text-text-tertiary" />
      </section>
    );
  }

  const zones = timezones.includes(form.timezone) ? timezones : [form.timezone, ...timezones];
  const hasSun = root != null && root.sunrise != null && root.sunset != null;

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-1">{t("settings.home")}</h2>
      <p className="text-caption text-text-tertiary mb-4">{t("settings.homeDescription")}</p>
      <div className="space-y-3">
        <div>
          <label htmlFor="home-name" className={FIELD_LABEL}>
            {t("settings.homeName")}
          </label>
          <input
            id="home-name"
            type="text"
            value={form.homeName}
            onChange={(e) => set("homeName", e.currentTarget.value)}
            placeholder={t("settings.homeNamePlaceholder")}
            className={INPUT}
          />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label htmlFor="home-latitude" className={FIELD_LABEL}>
              {t("settings.latitude")}
            </label>
            <input
              id="home-latitude"
              type="text"
              inputMode="decimal"
              value={form.latitude}
              onChange={(e) => set("latitude", e.currentTarget.value.replace(",", "."))}
              placeholder="48.8566"
              className={INPUT}
            />
          </div>
          <div>
            <label htmlFor="home-longitude" className={FIELD_LABEL}>
              {t("settings.longitude")}
            </label>
            <input
              id="home-longitude"
              type="text"
              inputMode="decimal"
              value={form.longitude}
              onChange={(e) => set("longitude", e.currentTarget.value.replace(",", "."))}
              placeholder="2.3522"
              className={INPUT}
            />
          </div>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <label htmlFor="home-sunrise" className={FIELD_LABEL}>
              {t("settings.sunriseOffset")}
            </label>
            <input
              id="home-sunrise"
              type="number"
              value={form.sunriseOffset}
              onChange={(e) => set("sunriseOffset", e.currentTarget.value)}
              className={INPUT}
            />
            <p className="text-caption text-text-tertiary mt-1">
              {t("settings.sunriseOffsetHelp")}
            </p>
          </div>
          <div>
            <label htmlFor="home-sunset" className={FIELD_LABEL}>
              {t("settings.sunsetOffset")}
            </label>
            <input
              id="home-sunset"
              type="number"
              value={form.sunsetOffset}
              onChange={(e) => set("sunsetOffset", e.currentTarget.value)}
              className={INPUT}
            />
            <p className="text-caption text-text-tertiary mt-1">{t("settings.sunsetOffsetHelp")}</p>
          </div>
        </div>
        <div className="pt-3 border-t border-border-light">
          <label htmlFor="home-timezone" className={FIELD_LABEL}>
            {t("settings.timezone")}
          </label>
          <select
            id="home-timezone"
            value={form.timezone}
            onChange={(e) => set("timezone", e.currentTarget.value)}
            className={INPUT}
          >
            {zones.map((zone) => (
              <option key={zone} value={zone}>
                {zone}
              </option>
            ))}
          </select>
        </div>
        <div className="pt-3 border-t border-border-light">
          <h3 className="text-small font-medium text-text-secondary mb-1">{t("settings.today")}</h3>
          {hasSun ? (
            <p className="text-small text-text">
              {t(root.isDaylight ? "settings.sunLineDay" : "settings.sunLineNight", {
                sunrise: root.sunrise,
                sunset: root.sunset,
              })}
            </p>
          ) : (
            <p className="text-caption text-text-tertiary">{t("settings.sunHint")}</p>
          )}
        </div>
        {error && <p className="text-small text-error">{error}</p>}
        {dirty && (
          <button onClick={save} disabled={saving} className={BUTTON_PRIMARY}>
            {saving ? t("common.saving") : t("common.save")}
          </button>
        )}
      </div>
    </section>
  );
}

/**
 * The Updates card (System tab, spec 068, R3): what the box has and Sowel's header does not. The
 * version, the check and the update are the badge's and the overlay's.
 */
function UpdatesCard() {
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
          checked={settings["update.autoCheck"] === "true"}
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
