// Ported from Sowel ui/src/components/settings/UserManagementSection.tsx (Sowel commit e706a146,
// UI 1.92.0), classes and texts unchanged (spec 077). Cut: the MFA reset button (the box has no
// second factor). Changed: the create form refuses a password under 8 characters with Sowel's
// `auth.passwordTooShort` (the box's rule, 8 to 128; Sowel's is 6); the first account's row (the
// first of the list) has its role and enabled controls disabled and no trash; `window.confirm`;
// Lucide icons with `strokeWidth` 1.5 (design system).
import { useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Loader2, Plus, Trash2 } from "lucide-react";
import { getUsers, createUser, updateUser, deleteUser } from "../../api";
import type { User, UserRole } from "../../types";
import { FIELD_LABEL } from "../ui/Modal";

/** The shortest password the box takes (spec 029). */
const MIN_PASSWORD = 8;

export function UserManagementSection({ currentUserId }: { currentUserId: string }) {
  const { t } = useTranslation();
  const [users, setUsers] = useState<User[]>([]);
  const [loading, setLoading] = useState(true);
  const [showAdd, setShowAdd] = useState(false);
  const [newUsername, setNewUsername] = useState("");
  const [newDisplayName, setNewDisplayName] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [newRole, setNewRole] = useState<UserRole>("standard");
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState("");
  const [rowError, setRowError] = useState("");

  const load = async () => {
    try {
      const data = await getUsers();
      setUsers(data);
    } catch {
      // ignore
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const handleCreate = async () => {
    setError("");
    if (!newUsername || !newDisplayName || !newPassword) return;
    if (newPassword.length < MIN_PASSWORD) {
      setError(t("auth.passwordTooShort"));
      return;
    }
    setCreating(true);
    try {
      await createUser({
        username: newUsername,
        displayName: newDisplayName,
        password: newPassword,
        role: newRole,
      });
      setShowAdd(false);
      setNewUsername("");
      setNewDisplayName("");
      setNewPassword("");
      setNewRole("standard");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : t("common.error"));
    } finally {
      setCreating(false);
    }
  };

  // The host refuses some row changes (the first account, one's own account). Its reason is shown
  // above the list, never swallowed.
  const runRowAction = async (action: () => Promise<unknown>) => {
    setRowError("");
    try {
      await action();
    } catch (err) {
      setRowError(err instanceof Error ? err.message : t("common.error"));
    }
    await load();
  };

  const handleToggleEnabled = (u: User) =>
    runRowAction(() => updateUser(u.id, { enabled: !u.enabled }));

  const handleChangeRole = (u: User, role: UserRole) =>
    runRowAction(() => updateUser(u.id, { role }));

  const handleDelete = async (u: User) => {
    if (u.id === currentUserId) return;
    if (!window.confirm(t("settings.deleteUserConfirm", { name: u.displayName }))) return;
    await runRowAction(() => deleteUser(u.id));
  };

  return (
    <section className="card p-5">
      <div className="flex items-center justify-between mb-4">
        <h2 className="text-body font-semibold text-text">{t("settings.userManagement")}</h2>
        <button
          onClick={() => setShowAdd(!showAdd)}
          className="flex items-center gap-1.5 text-small text-primary hover:text-primary-hover font-medium cursor-pointer"
        >
          <Plus size={14} strokeWidth={1.5} />
          {t("settings.addUser")}
        </button>
      </div>

      {showAdd && (
        <div className="mb-4 p-4 bg-background rounded-md space-y-3">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="new-user-username" className={FIELD_LABEL}>
                {t("auth.username")}
              </label>
              <input
                id="new-user-username"
                type="text"
                value={newUsername}
                onChange={(e) => setNewUsername(e.currentTarget.value)}
                className="w-full px-3 py-2 text-body border border-border bg-surface rounded-sm text-text focus:outline-none focus:border-primary"
              />
            </div>
            <div>
              <label htmlFor="new-user-display-name" className={FIELD_LABEL}>
                {t("auth.displayName")}
              </label>
              <input
                id="new-user-display-name"
                type="text"
                value={newDisplayName}
                onChange={(e) => setNewDisplayName(e.currentTarget.value)}
                className="w-full px-3 py-2 text-body border border-border bg-surface rounded-sm text-text focus:outline-none focus:border-primary"
              />
            </div>
            <div>
              <label htmlFor="new-user-password" className={FIELD_LABEL}>
                {t("auth.password")}
              </label>
              <input
                id="new-user-password"
                type="password"
                value={newPassword}
                onChange={(e) => setNewPassword(e.currentTarget.value)}
                className="w-full px-3 py-2 text-body border border-border bg-surface rounded-sm text-text focus:outline-none focus:border-primary"
              />
            </div>
            <div>
              <label htmlFor="new-user-role" className={FIELD_LABEL}>
                {t("settings.role")}
              </label>
              <select
                id="new-user-role"
                value={newRole}
                onChange={(e) => setNewRole(e.currentTarget.value as UserRole)}
                className="w-full px-3 py-2 text-body border border-border bg-surface rounded-sm text-text focus:outline-none focus:border-primary"
              >
                <option value="standard">standard</option>
                <option value="admin">admin</option>
              </select>
            </div>
          </div>
          {error && <p className="text-small text-error">{error}</p>}
          <div className="flex gap-2">
            <button
              onClick={handleCreate}
              disabled={creating || !newUsername || !newDisplayName || !newPassword}
              className="px-4 py-2 text-small font-medium bg-primary-fill text-white rounded-sm hover:bg-primary-fill-hover transition-colors disabled:opacity-50"
            >
              {creating ? t("common.creating") : t("common.create")}
            </button>
            <button
              onClick={() => setShowAdd(false)}
              className="px-4 py-2 text-small font-medium text-text-secondary hover:text-text rounded-sm border border-border hover:bg-border-light transition-colors"
            >
              {t("common.cancel")}
            </button>
          </div>
        </div>
      )}

      {rowError && (
        <p role="alert" className="mb-3 text-small text-error">
          {rowError}
        </p>
      )}

      {loading ? (
        <Loader2 size={16} strokeWidth={1.5} className="animate-spin text-text-tertiary" />
      ) : (
        <div className="space-y-2">
          {users.map((u, index) => {
            // The own row and the first account's (the first of the list) cannot change.
            const fixed = u.id === currentUserId || index === 0;
            return (
              <div
                key={u.id}
                className="flex items-center justify-between py-2 px-3 bg-background rounded-sm border border-border"
              >
                <div className="flex items-center gap-3">
                  <div>
                    <span className="text-small font-medium text-text">{u.displayName}</span>
                    <span className="text-micro text-text-tertiary ml-1.5">@{u.username}</span>
                  </div>
                  <select
                    value={u.role}
                    aria-label={`${t("settings.role")} ${u.username}`}
                    onChange={(e) => handleChangeRole(u, e.currentTarget.value as UserRole)}
                    className="text-micro px-2 py-0.5 border border-border bg-surface rounded-sm text-text-secondary"
                    disabled={fixed}
                  >
                    <option value="standard">standard</option>
                    <option value="admin">admin</option>
                  </select>
                  <button
                    onClick={() => handleToggleEnabled(u)}
                    disabled={fixed}
                    className={`text-micro px-2 py-0.5 rounded-sm font-medium cursor-pointer ${
                      u.enabled ? "bg-success/10 text-success" : "bg-error/10 text-error"
                    } ${fixed ? "opacity-50 cursor-not-allowed" : ""}`}
                  >
                    {u.enabled ? t("settings.enabled") : t("common.disabled")}
                  </button>
                </div>
                <div className="flex items-center gap-1">
                  {u.id !== currentUserId && index !== 0 && (
                    <button
                      onClick={() => handleDelete(u)}
                      className="p-1.5 text-text-tertiary hover:text-error rounded-sm cursor-pointer"
                      title={t("common.delete")}
                    >
                      <Trash2 size={14} strokeWidth={1.5} />
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
