// The Logement page (spec 073, R2; Sowel's `HousePage`): the Home card of spec 026, moved as it is from
// the former Settings page. Changes from Sowel: the time zone is a select over
// `GET /api/v1/settings/timezones` (D41) in place of Sowel's read-only source line; no restart toast
// (the box applies a new location at once); a "Today" line from the root zone's aggregation.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { getSettings, getTimezones, saveSettings } from "../../api";
import { useZoneAggregation } from "../../store/useZoneAggregation";
import { useHomeSettings } from "../../store/useHomeSettings";
import { useTimezone } from "../../store/useTimezone";
import { ROOT_ZONE_ID } from "../../zones";
import { formErrorText } from "../../lib/form-error";
import { TOP_LEVEL_H1 } from "../../lib/page-title";
import { BUTTON_PRIMARY, FIELD_LABEL } from "../ui/Modal";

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

export function HousePage() {
  const { t } = useTranslation();
  return (
    <div>
      <h1 className={`${TOP_LEVEL_H1} text-display font-semibold text-text mb-4`}>
        {t("nav.house")}
      </h1>
      <div className="space-y-6 max-w-[720px]">
        <HomeSettingsSection />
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
