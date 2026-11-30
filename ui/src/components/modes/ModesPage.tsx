// Written for Solite (spec 061). Not Sowel's ModesPage (cards with a switch each, which does not
// show that the modes of a group exclude each other): each group is one segmented choice (a tap
// picks the mode, a tap on the active one clears the group), the ungrouped modes are switches.
// Editing is a modal (`ModeForm`). Sowel's tokens and classes only. "Add mode" and the pencil are
// the administrator's, as Sowel's `isAdmin` (spec 077); the switches stay for every user.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertCircle, Layers, Loader2, Pencil, Plus } from "lucide-react";
import type { ModeWithDetails } from "../../types";
import { useModes } from "../../store/useModes";
import { useAuth } from "../../store/useAuth";
import { apiErrorStatus } from "../../lib/api-error";
import { PageHeader, PageHeaderButton } from "../layout/PageHeader";
import { Switch } from "../ui/Switch";
import { ModeForm, type ModeFormValues } from "./ModeForm";

/** The groups with their modes, by name; the ungrouped modes apart. */
export function splitGroups(modes: ModeWithDetails[]): {
  groups: { name: string; modes: ModeWithDetails[] }[];
  ungrouped: ModeWithDetails[];
} {
  const byName = (a: ModeWithDetails, b: ModeWithDetails) => a.name.localeCompare(b.name);
  const groups = new Map<string, ModeWithDetails[]>();
  const ungrouped: ModeWithDetails[] = [];
  for (const mode of modes) {
    if (!mode.group) ungrouped.push(mode);
    else groups.set(mode.group, [...(groups.get(mode.group) ?? []), mode]);
  }
  return {
    groups: [...groups.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([name, list]) => ({ name, modes: list.sort(byName) })),
    ungrouped: ungrouped.sort(byName),
  };
}

export function ModesPage() {
  const { t } = useTranslation();
  const modes = useModes((s) => s.modes);
  const loading = useModes((s) => s.loading);
  const loaded = useModes((s) => s.loaded);
  const error = useModes((s) => s.error);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const [form, setForm] = useState<{ mode: ModeWithDetails | null } | null>(null);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    void useModes.getState().fetchModes();
  }, []);

  const { groups, ungrouped } = splitGroups(modes);
  const groupNames = groups.map((g) => g.name);

  const toggle = async (mode: ModeWithDetails) => {
    setFailure(null);
    try {
      if (mode.active) await useModes.getState().deactivateMode(mode.id);
      else await useModes.getState().activateMode(mode.id);
    } catch (err) {
      // Deleted meanwhile by another browser: the list is read again.
      if (apiErrorStatus(err) === 404) void useModes.getState().fetchModes();
      setFailure(err instanceof Error ? err.message : t("common.error"));
    }
  };

  const toValues = (data: ModeFormValues) => ({
    name: data.name,
    icon: data.icon || null,
    description: data.description || null,
    group: data.group || null,
  });

  // The pencil is the administrator's, as Sowel's `isAdmin` (spec 077); the switches stay.
  const edit = (mode: ModeWithDetails) =>
    isAdmin && (
      <button
        type="button"
        onClick={() => setForm({ mode })}
        aria-label={t("modes.editMode", { name: mode.name })}
        title={t("modes.editMode", { name: mode.name })}
        className="p-1.5 text-text-tertiary hover:text-text-secondary transition-colors"
      >
        <Pencil size={14} strokeWidth={1.5} />
      </button>
    );

  return (
    <div>
      <PageHeader
        title={t("modes.title")}
        subtitle={modes.length > 0 ? t("modes.count", { count: modes.length }) : undefined}
        actions={
          isAdmin ? (
            <PageHeaderButton
              icon={Plus}
              label={t("modes.addMode")}
              onClick={() => setForm({ mode: null })}
            />
          ) : undefined
        }
      />

      {failure && <p className="text-small text-error mb-3">{failure}</p>}

      {loading && !loaded ? (
        <div className="flex items-center justify-center py-20">
          <Loader2 size={24} className="animate-spin text-text-tertiary" />
        </div>
      ) : error && !loaded ? (
        <div className="flex flex-col items-center justify-center py-20 text-center">
          <div className="w-16 h-16 rounded-full bg-error/10 flex items-center justify-center mb-4">
            <AlertCircle size={28} strokeWidth={1.5} className="text-error" />
          </div>
          <h3 className="text-lead font-medium text-text mb-1">{t("modes.error.title")}</h3>
          <p className="text-small text-text-secondary max-w-[320px] mb-4">{error}</p>
          <button
            onClick={() => void useModes.getState().fetchModes()}
            className="px-4 py-2 bg-primary-fill text-white text-small font-medium rounded-sm hover:bg-primary-fill-hover transition-colors duration-150 ease-out"
          >
            {t("common.retry")}
          </button>
        </div>
      ) : modes.length === 0 ? (
        <div className="flex flex-col items-center justify-center py-20 text-center">
          <div className="w-16 h-16 rounded-full bg-border-light flex items-center justify-center mb-4">
            <Layers size={28} strokeWidth={1.5} className="text-text-tertiary" />
          </div>
          <h3 className="text-lead font-medium text-text mb-1">{t("modes.empty.title")}</h3>
          <p className="text-small text-text-secondary max-w-[320px]">{t("modes.empty.message")}</p>
        </div>
      ) : (
        <div className="space-y-3 max-w-[720px]">
          {groups.map((group) => (
            <section key={group.name} className="card px-4 py-3" aria-label={group.name}>
              <h2 className="text-small font-medium text-text-secondary mb-2">{group.name}</h2>
              <div
                role="radiogroup"
                aria-label={group.name}
                className="flex flex-wrap gap-1 p-1 bg-border-light rounded-md"
              >
                {group.modes.map((mode) => (
                  <button
                    key={mode.id}
                    type="button"
                    role="radio"
                    aria-checked={mode.active}
                    onClick={() => void toggle(mode)}
                    title={mode.active ? t("modes.clear") : t("modes.pick")}
                    className={`flex-1 min-w-[88px] px-3 py-2 rounded-sm text-small font-medium transition-colors duration-150 ${
                      mode.active
                        ? "bg-primary-fill text-white"
                        : "text-text-secondary hover:bg-surface"
                    }`}
                  >
                    {mode.name}
                  </button>
                ))}
              </div>
              {isAdmin && (
                <div className="flex flex-wrap items-center gap-x-3 mt-1 text-micro text-text-tertiary">
                  {group.modes.map((mode) => (
                    <span key={mode.id} className="inline-flex items-center">
                      {mode.name}
                      {edit(mode)}
                    </span>
                  ))}
                </div>
              )}
            </section>
          ))}
          {ungrouped.length > 0 && (
            <section className="card divide-y divide-border-light">
              {ungrouped.map((mode) => (
                <div key={mode.id} className="flex items-center gap-3 px-4 py-3">
                  <div className="flex-1 min-w-0">
                    <div className="text-body font-medium text-text truncate">{mode.name}</div>
                    {mode.description && (
                      <div className="text-caption text-text-secondary truncate">
                        {mode.description}
                      </div>
                    )}
                  </div>
                  {edit(mode)}
                  <Switch
                    checked={mode.active}
                    onChange={() => void toggle(mode)}
                    label={mode.name}
                    title={mode.active ? t("modes.deactivate") : t("modes.activate")}
                  />
                </div>
              ))}
            </section>
          )}
        </div>
      )}

      {form && (
        <ModeForm
          key={form.mode?.id ?? "new"}
          title={form.mode ? t("modes.editTitle") : t("modes.createMode")}
          initial={
            form.mode
              ? {
                  name: form.mode.name,
                  icon: form.mode.icon ?? "",
                  description: form.mode.description ?? "",
                  group: form.mode.group ?? "",
                }
              : undefined
          }
          groups={groupNames}
          onSubmit={async (data) => {
            if (form.mode) {
              try {
                await useModes.getState().updateMode(form.mode.id, toValues(data));
              } catch (err) {
                if (apiErrorStatus(err) === 404) void useModes.getState().fetchModes();
                throw err;
              }
            } else {
              await useModes.getState().createMode(toValues(data));
            }
          }}
          onDelete={
            form.mode
              ? async () => {
                  try {
                    await useModes.getState().deleteMode(form.mode!.id);
                  } catch (err) {
                    if (apiErrorStatus(err) === 404) void useModes.getState().fetchModes();
                    throw err;
                  }
                }
              : undefined
          }
          onClose={() => setForm(null)}
        />
      )}
    </div>
  );
}
