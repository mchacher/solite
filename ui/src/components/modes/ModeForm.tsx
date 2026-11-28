// Written for Solite (spec 061), from Sowel's ui/src/components/modes/ModeForm.tsx (Sowel commit
// ac08a331) for the fields and the texts; the modal shell is `ui/Modal` as the zones' form. Added:
// the group, with the groups that exist as suggestions (a group is only the name its modes
// carry), the icon, and the delete.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { formErrorText } from "../../lib/form-error";
import { BUTTON_PRIMARY, BUTTON_SECONDARY, FIELD_INPUT, FIELD_LABEL, Modal } from "../ui/Modal";

export interface ModeFormValues {
  name: string;
  icon: string;
  description: string;
  group: string;
}

interface ModeFormProps {
  /** If provided, we're editing this mode. */
  initial?: Partial<ModeFormValues>;
  /** The groups the other modes carry. */
  groups: string[];
  onSubmit: (data: ModeFormValues) => Promise<void>;
  /** Editing only: deletes the mode. */
  onDelete?: () => Promise<void>;
  onClose: () => void;
  title: string;
}

export function ModeForm({ initial, groups, onSubmit, onDelete, onClose, title }: ModeFormProps) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial?.name ?? "");
  const [icon, setIcon] = useState(initial?.icon ?? "");
  const [description, setDescription] = useState(initial?.description ?? "");
  const [group, setGroup] = useState(initial?.group ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = async (action: () => Promise<void>) => {
    setSaving(true);
    setError(null);
    try {
      await action();
      onClose();
    } catch (err) {
      setError(formErrorText(err, t));
    } finally {
      setSaving(false);
    }
  };

  const handleSubmit = (e: { preventDefault: () => void }) => {
    e.preventDefault();
    if (!name.trim() || saving) return;
    void run(() =>
      onSubmit({
        name: name.trim(),
        icon: icon.trim(),
        description: description.trim(),
        group: group.trim(),
      }),
    );
  };

  const handleDelete = () => {
    if (!onDelete || saving) return;
    if (!window.confirm(t("modes.deleteConfirm", { name: initial?.name ?? "" }))) return;
    void run(onDelete);
  };

  return (
    <Modal title={title} onClose={onClose}>
      <form onSubmit={handleSubmit} className="p-6 space-y-4 overflow-y-auto">
        <div>
          <label htmlFor="mode-name" className={FIELD_LABEL}>
            {t("modes.form.name")}
          </label>
          <input
            id="mode-name"
            type="text"
            value={name}
            onChange={(e) => setName((e.target as HTMLInputElement).value)}
            placeholder={t("modes.form.namePlaceholder")}
            className={FIELD_INPUT}
            autoFocus
            maxLength={64}
          />
        </div>

        <div>
          <label htmlFor="mode-group" className={FIELD_LABEL}>
            {t("modes.form.group")}
            <span className="text-text-tertiary font-normal ml-1">({t("common.optional")})</span>
          </label>
          <input
            id="mode-group"
            type="text"
            list="mode-groups"
            value={group}
            onChange={(e) => setGroup((e.target as HTMLInputElement).value)}
            placeholder={t("modes.form.groupPlaceholder")}
            className={FIELD_INPUT}
            maxLength={50}
          />
          <datalist id="mode-groups">
            {groups.map((g) => (
              <option key={g} value={g} />
            ))}
          </datalist>
          <p className="text-micro text-text-tertiary mt-1">{t("modes.form.groupHelp")}</p>
        </div>

        <div>
          <label htmlFor="mode-description" className={FIELD_LABEL}>
            {t("modes.form.description")}
            <span className="text-text-tertiary font-normal ml-1">({t("common.optional")})</span>
          </label>
          <input
            id="mode-description"
            type="text"
            value={description}
            onChange={(e) => setDescription((e.target as HTMLInputElement).value)}
            className={FIELD_INPUT}
            maxLength={500}
          />
        </div>

        <div>
          <label htmlFor="mode-icon" className={FIELD_LABEL}>
            {t("modes.form.icon")}
            <span className="text-text-tertiary font-normal ml-1">({t("common.optional")})</span>
          </label>
          <input
            id="mode-icon"
            type="text"
            value={icon}
            onChange={(e) => setIcon((e.target as HTMLInputElement).value)}
            placeholder="moon, sun, plane..."
            className={FIELD_INPUT}
            maxLength={32}
          />
        </div>

        {error && <p className="text-small text-error">{error}</p>}

        <div className="flex items-center gap-3 pt-2">
          {onDelete && (
            <button
              type="button"
              onClick={handleDelete}
              disabled={saving}
              className="px-4 py-2 text-small font-medium text-error border border-error/40 rounded-sm hover:bg-error/10 transition-colors duration-150 disabled:opacity-50"
            >
              {t("common.delete")}
            </button>
          )}
          <div className="flex-1" />
          <button type="button" onClick={onClose} className={BUTTON_SECONDARY}>
            {t("common.cancel")}
          </button>
          <button type="submit" disabled={!name.trim() || saving} className={BUTTON_PRIMARY}>
            {saving ? t("common.saving") : initial ? t("common.save") : t("common.create")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
