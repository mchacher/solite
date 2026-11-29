// Ported from Sowel ui/src/components/recipes/RecipeSettings.tsx (Sowel commit 5da84dc1, UI 1.87.0;
// spec 070): the shell, a 720 px dialog on a computer and a full page on a phone, with its focus
// trap, Escape and the press that starts inside and ends on the backdrop. Cuts: the rail of
// sections and the "changed" marks. The fields, their checks and Save are Solite's `RecipeForm`
// (spec 060), which also holds Delete (confirmed) and, at its foot beside Delete and away from
// Save, the Duplicate button that opens `DuplicateRecipeModal` (through `onDuplicate`).
import { useEffect, useRef, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { ArrowLeft, X } from "lucide-react";
import type {
  EquipmentWithDetails,
  RecipeInfo,
  RecipeInstance,
  ZoneAggregatedData,
} from "../../types";
import { recipeName } from "../../lib/recipe-i18n";
import { useIsMobile } from "../../hooks/useIsMobile";
import { RecipeForm } from "./RecipeForm";
import { RecipeIconTile } from "./RecipeIconTile";

/**
 * A recipe instance's settings: a dialog on a computer, a full-screen page on a phone.
 */
export function RecipeSettings({
  instance,
  recipe,
  zoneId,
  zoneEquipments,
  aggregate,
  context,
  alarm,
  onClose,
  onDuplicate,
  returnFocus,
}: {
  instance: RecipeInstance;
  recipe: RecipeInfo;
  zoneId: string;
  /** The equipments of the room (not of its sub-rooms). */
  zoneEquipments: EquipmentWithDetails[];
  aggregate: ZoneAggregatedData | undefined;
  /** The instance's second line, to name it under the title. */
  context: string;
  alarm: boolean;
  onClose: () => void;
  onDuplicate: () => void;
  /** Where focus goes back on close: the row's opener (the "Settings" button is gone). */
  returnFocus?: RefObject<HTMLElement | null>;
}) {
  const { t, i18n } = useTranslation();
  const isMobile = useIsMobile();

  // A modal: focus moves in, Tab stays in, Escape closes, and focus goes back to the row on close.
  const panelRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    panelRef.current?.focus();
    const back = returnFocus?.current;
    return () => back?.focus?.();
  }, [returnFocus]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
        return;
      }
      if (e.key !== "Tab" || !panelRef.current) return;
      const focusable = panelRef.current.querySelectorAll<HTMLElement>(
        'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea, [tabindex]:not([tabindex="-1"])',
      );
      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (e.shiftKey && (active === first || active === panelRef.current)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && active === last) {
        e.preventDefault();
        first.focus();
      }
    };
    // The window the listener was added to: a cleanup that runs late (a test's timer after its
    // page is gone) removes it from that one, never reaching for a global that may be gone.
    const win = window;
    win.addEventListener("keydown", onKey);
    return () => win.removeEventListener("keydown", onKey);
  }, [onClose]);
  // A press that starts inside the dialog and ends on the backdrop (a text selection dragged out)
  // must not close it and drop the edits.
  const pressedOnBackdrop = useRef(false);

  const name = recipeName(recipe, i18n.language);
  const subtitle = (
    <span className={alarm ? "text-error" : ""}>{context ? `${name}, ${context}` : name}</span>
  );
  const form = (
    <RecipeForm
      recipe={recipe}
      zoneId={zoneId}
      equipments={zoneEquipments}
      aggregate={aggregate}
      instance={instance}
      onClose={onClose}
      onDuplicate={onDuplicate}
      pinned
    />
  );

  if (isMobile) {
    return createPortal(
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("recipes.settingsOf", { name })}
        ref={panelRef}
        tabIndex={-1}
        className="fixed inset-0 z-50 bg-surface flex flex-col pl-[env(safe-area-inset-left)] pr-[env(safe-area-inset-right)] focus:outline-none"
      >
        <div className="grid grid-cols-[44px_1fr_44px] items-center border-b border-border-light pt-[env(safe-area-inset-top)]">
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.back")}
            className="w-11 h-11 flex items-center justify-center text-primary"
          >
            <ArrowLeft size={20} strokeWidth={1.5} />
          </button>
          <div className="text-center min-w-0 py-2">
            <h2 className="text-lead font-semibold text-text">{t("recipes.settings")}</h2>
            <p className="text-caption text-text-secondary truncate">{subtitle}</p>
          </div>
          <span />
        </div>
        {form}
      </div>,
      document.body,
    );
  }

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      data-testid="recipe-settings-backdrop"
      onMouseDown={(e) => {
        pressedOnBackdrop.current = e.target === e.currentTarget;
      }}
      onClick={(e) => {
        if (pressedOnBackdrop.current && e.target === e.currentTarget) onClose();
        pressedOnBackdrop.current = false;
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("recipes.settingsOf", { name })}
        ref={panelRef}
        tabIndex={-1}
        className="bg-surface rounded-lg shadow-lg w-full max-w-[720px] max-h-[min(720px,100%)] flex flex-col overflow-hidden focus:outline-none"
      >
        <div className="grid grid-cols-[36px_1fr_auto] gap-x-3 items-center px-5 py-4 border-b border-border-light">
          <RecipeIconTile
            icon={recipe.icon}
            enabled={instance.enabled}
            alarm={alarm}
            className="row-span-2"
          />
          <h2 className="text-lead font-semibold text-text">{t("recipes.settings")}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="row-span-2 w-8 h-8 rounded-sm flex items-center justify-center text-text-tertiary hover:text-text hover:bg-border-light/60 transition-colors duration-150"
          >
            <X size={18} strokeWidth={1.5} />
          </button>
          <p className="text-small text-text-secondary truncate min-w-0">{subtitle}</p>
        </div>
        {form}
      </div>
    </div>,
    document.body,
  );
}
