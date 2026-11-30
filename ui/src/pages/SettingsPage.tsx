// Ported from Sowel ui/src/pages/SettingsPage.tsx (Sowel commit e706a146, UI 1.92.0, spec 220):
// My account, classes and texts unchanged (spec 077); the `PreferencesSection` unchanged
// (spec 078). Cuts: the Notifications tab, `TwoFactorSection` and `ApiTokensSection`, the tab bar's scroll-into-view (two tabs never overflow). Changed: no
// router, so the page takes the hash address (`?tab=`) and an old link is sent on with
// `window.location.replace`; the language is kept under `solite_language`
// (`changeLanguage` stores it, so Sowel's `sowel_language` line is not repeated; a failed
// request is caught, where Sowel's click leaves an unhandled rejection); the new password is checked at 8 characters (the box's rule, 8 to
// 128; Sowel's is 6) with Sowel's `auth.passwordTooShort`; the success message shows (Sowel resets
// it at once); Lucide icons with `strokeWidth` 1.5.
import { useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Eye, EyeOff } from "lucide-react";
import { useAuth } from "../store/useAuth";
import { setTheme, type ThemeSetting } from "../theme";
import { updateMe } from "../api";
import type { User } from "../types";
import { initialAccountTab, legacySettingsTarget, tabFromHash } from "../lib/settings-tab";
import type { AccountTab } from "../lib/settings-tab";
import { FIELD_LABEL } from "../components/ui/Modal";
import { TOP_LEVEL_H1 } from "../lib/page-title";

/** The shortest password the box takes (spec 029). */
const MIN_PASSWORD = 8;

/**
 * My account: what concerns the person logged in, for every role. The home's configuration lives
 * in the Administration pages; an old `?tab=` link to one of them is sent on.
 */
export function SettingsPage({ hash = "" }: { hash?: string }) {
  const { t, i18n } = useTranslation();
  const user = useAuth((s) => s.user);
  const fetchMe = useAuth((s) => s.fetchMe);
  const updatePreferences = useAuth((s) => s.updatePreferences);
  const isAdmin = user?.role === "admin";
  const param = tabFromHash(hash);
  const legacyTarget = legacySettingsTarget(param, isAdmin);
  const [activeTab, setActiveTab] = useState<AccountTab>(() => initialAccountTab(param));

  useEffect(() => {
    if (legacyTarget) window.location.replace(legacyTarget);
  }, [legacyTarget]);
  if (legacyTarget) return null;

  const tabs: { id: AccountTab; label: string }[] = [
    { id: "profile", label: t("account.tabs.profile") },
    { id: "security", label: t("account.tabs.security") },
  ];

  return (
    <div>
      <div className="mb-3 lg:mb-5">
        <h1 className={TOP_LEVEL_H1}>{t("account.title")}</h1>
      </div>

      {/* Tabs: on a phone the bar bleeds to both screen edges. The grey line sits on the wrapper
          and the scroller overlaps it by 1 px, so the active tab's underline replaces it. */}
      <div className="-mx-4 sm:mx-0 mb-6 border-b border-border">
        <div
          role="tablist"
          className="relative -mb-px flex items-center gap-1 px-4 sm:px-0 overflow-x-auto whitespace-nowrap [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          {tabs.map((tab) => (
            <button
              key={tab.id}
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

      {/* Tab content */}
      <div className="max-w-[720px]">
        {activeTab === "profile" && (
          <div className="space-y-6">
            <ProfileSection
              user={user}
              onSave={async (displayName) => {
                await updateMe({ displayName });
                await fetchMe();
              }}
            />
            <PreferencesSection
              language={
                user?.preferences?.language ?? (i18n.language.startsWith("fr") ? "fr" : "en")
              }
              onLanguageChange={async (lang) => {
                i18n.changeLanguage(lang);
                if (user) {
                  // A failed request shows nothing and the choice stays in this browser.
                  await updatePreferences({ ...user.preferences, language: lang }).catch(() => {});
                }
              }}
              theme={
                user?.preferences?.theme ??
                (localStorage.getItem("sowel_theme") as ThemeSetting | null) ??
                "system"
              }
              onThemeChange={async (theme) => {
                setTheme(theme);
                if (user) {
                  // The language on screen, not the account's: a choice not yet answered stays.
                  const language = i18n.language.startsWith("fr") ? "fr" : "en";
                  await updatePreferences({ ...user.preferences, language, theme }).catch(() => {});
                }
              }}
            />
          </div>
        )}

        {activeTab === "security" && (
          <div className="space-y-6">
            <ChangePasswordSection />
          </div>
        )}
      </div>
    </div>
  );
}

// ============================================================
// Profile
// ============================================================

function ProfileSection({
  user,
  onSave,
}: {
  user: User | null;
  onSave: (displayName: string) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [displayName, setDisplayName] = useState(user?.displayName ?? "");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (user) setDisplayName(user.displayName);
  }, [user]);

  const dirty = displayName !== (user?.displayName ?? "");

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-4">{t("settings.profile")}</h2>
      <div className="space-y-3">
        <div className="grid grid-cols-2 gap-4">
          <div>
            <span className={FIELD_LABEL}>{t("auth.username")}</span>
            <p className="text-body text-text-secondary">{user?.username}</p>
          </div>
          <div>
            <span className={FIELD_LABEL}>{t("settings.role")}</span>
            <p className="text-body text-text-secondary capitalize">{user?.role}</p>
          </div>
        </div>
        <div>
          <label htmlFor="profile-display-name" className={FIELD_LABEL}>
            {t("auth.displayName")}
          </label>
          <input
            id="profile-display-name"
            type="text"
            value={displayName}
            onChange={(e) => setDisplayName(e.currentTarget.value)}
            className="w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text focus:outline-none focus:border-primary"
          />
        </div>
        {dirty && (
          <button
            onClick={async () => {
              setSaving(true);
              try {
                await onSave(displayName);
              } finally {
                setSaving(false);
              }
            }}
            disabled={saving}
            className="px-4 py-2 text-small font-medium bg-primary-fill text-white rounded-sm hover:bg-primary-fill-hover transition-colors disabled:opacity-50"
          >
            {saving ? t("common.saving") : t("common.save")}
          </button>
        )}
      </div>
    </section>
  );
}

// ============================================================
// Preferences
// ============================================================

function PreferencesSection({
  language,
  onLanguageChange,
  theme,
  onThemeChange,
}: {
  language: string;
  onLanguageChange: (lang: "fr" | "en") => Promise<void>;
  theme: ThemeSetting;
  onThemeChange: (theme: ThemeSetting) => Promise<void>;
}) {
  const { t } = useTranslation();

  return (
    <section className="card p-5">
      <h2 className="text-body font-semibold text-text mb-4">{t("settings.preferences")}</h2>
      <div className="space-y-4">
        <div>
          <label className={FIELD_LABEL}>{t("settings.language")}</label>
          <div className="flex gap-2">
            {(["en", "fr"] as const).map((lang) => (
              <button
                key={lang}
                onClick={() => onLanguageChange(lang)}
                className={`px-4 py-2 text-small font-medium rounded-sm border transition-colors cursor-pointer ${
                  language === lang
                    ? "bg-primary-fill text-white border-primary-fill"
                    : "bg-background text-text-secondary border-border hover:border-primary hover:text-text"
                }`}
              >
                {lang === "en" ? t("settings.languageEn") : t("settings.languageFr")}
              </button>
            ))}
          </div>
        </div>
        <div>
          <label className={FIELD_LABEL}>{t("settings.theme")}</label>
          <div className="flex gap-2">
            {(["light", "system", "dark"] as const).map((opt) => (
              <button
                key={opt}
                onClick={() => onThemeChange(opt)}
                className={`px-4 py-2 text-small font-medium rounded-sm border transition-colors cursor-pointer ${
                  theme === opt
                    ? "bg-primary-fill text-white border-primary-fill"
                    : "bg-background text-text-secondary border-border hover:border-primary hover:text-text"
                }`}
              >
                {t(`settings.theme${opt.charAt(0).toUpperCase() + opt.slice(1)}`)}
              </button>
            ))}
          </div>
        </div>
      </div>
    </section>
  );
}

// ============================================================
// Change Password
// ============================================================

function ChangePasswordSection() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [error, setError] = useState("");
  const [success, setSuccess] = useState(false);
  const [saving, setSaving] = useState(false);
  const [showCurrent, setShowCurrent] = useState(false);
  const [showNew, setShowNew] = useState(false);

  const reset = () => {
    setCurrentPassword("");
    setNewPassword("");
    setConfirmPassword("");
    setError("");
    setSuccess(false);
    setShowCurrent(false);
    setShowNew(false);
  };

  const handleSubmit = async () => {
    setError("");
    if (newPassword !== confirmPassword) {
      setError(t("auth.passwordMismatch"));
      return;
    }
    if (newPassword.length < MIN_PASSWORD) {
      setError(t("auth.passwordTooShort"));
      return;
    }
    setSaving(true);
    try {
      await useAuth.getState().changePassword(currentPassword, newPassword);
      // Sowel calls `reset()` after `setSuccess(true)`, which hides the message at once.
      reset();
      setSuccess(true);
      setTimeout(() => {
        setOpen(false);
        setSuccess(false);
      }, 2000);
    } catch (err) {
      setError(err instanceof Error ? err.message : t("common.error"));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="card p-5">
      <div className="flex items-center justify-between">
        <h2 className="text-body font-semibold text-text">{t("settings.changePassword")}</h2>
        {!open && (
          <button
            onClick={() => {
              setOpen(true);
              reset();
            }}
            className="text-small text-primary hover:text-primary-hover font-medium cursor-pointer"
          >
            {t("common.edit")}
          </button>
        )}
      </div>
      {open && (
        <div className="mt-4 space-y-3">
          <div className="relative">
            <label htmlFor="current-password" className={FIELD_LABEL}>
              {t("settings.currentPassword")}
            </label>
            <input
              id="current-password"
              type={(showCurrent ? "text" : "password") as "text"}
              value={currentPassword}
              onChange={(e) => setCurrentPassword(e.currentTarget.value)}
              className="w-full px-3 py-2 pr-9 text-body bg-background border border-border rounded-sm text-text focus:outline-none focus:border-primary"
            />
            <button
              type="button"
              onClick={() => setShowCurrent(!showCurrent)}
              className="absolute right-2 top-[26px] text-text-tertiary hover:text-text-secondary cursor-pointer"
            >
              {showCurrent ? (
                <EyeOff size={14} strokeWidth={1.5} />
              ) : (
                <Eye size={14} strokeWidth={1.5} />
              )}
            </button>
          </div>
          <div className="relative">
            <label htmlFor="new-password" className={FIELD_LABEL}>
              {t("settings.newPassword")}
            </label>
            <input
              id="new-password"
              type={(showNew ? "text" : "password") as "text"}
              value={newPassword}
              onChange={(e) => setNewPassword(e.currentTarget.value)}
              className="w-full px-3 py-2 pr-9 text-body bg-background border border-border rounded-sm text-text focus:outline-none focus:border-primary"
            />
            <button
              type="button"
              onClick={() => setShowNew(!showNew)}
              className="absolute right-2 top-[26px] text-text-tertiary hover:text-text-secondary cursor-pointer"
            >
              {showNew ? (
                <EyeOff size={14} strokeWidth={1.5} />
              ) : (
                <Eye size={14} strokeWidth={1.5} />
              )}
            </button>
          </div>
          <div>
            <label htmlFor="confirm-password" className={FIELD_LABEL}>
              {t("settings.confirmNewPassword")}
            </label>
            <input
              id="confirm-password"
              type="password"
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.currentTarget.value)}
              className="w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text focus:outline-none focus:border-primary"
            />
          </div>
          {error && <p className="text-small text-error">{error}</p>}
          {success && <p className="text-small text-success">{t("settings.passwordChanged")}</p>}
          <div className="flex gap-2">
            <button
              onClick={handleSubmit}
              disabled={saving || !currentPassword || !newPassword || !confirmPassword}
              className="px-4 py-2 text-small font-medium bg-primary-fill text-white rounded-sm hover:bg-primary-fill-hover transition-colors disabled:opacity-50"
            >
              {saving ? t("common.saving") : t("common.save")}
            </button>
            <button
              onClick={() => {
                setOpen(false);
                reset();
              }}
              className="px-4 py-2 text-small font-medium text-text-secondary hover:text-text rounded-sm border border-border hover:bg-border-light transition-colors"
            >
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
