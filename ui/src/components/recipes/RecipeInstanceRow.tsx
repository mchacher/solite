// Ported from Sowel ui/src/components/recipes/RecipeInstanceRow.tsx (Sowel commit 5da84dc1, UI
// 1.87.0; spec 070). The Settings button and the enable switch are the administrator's, as Sowel's
// `isAdmin` (spec 077); the row takes its recipe and the room's equipments from its section. Added (Solite's): a refusal of the switch
// shows its text for 5 s, and an instance whose recipe the host does not have (its id is not in
// `GET /recipes`) keeps its row: switch off and disabled, a "Recipe not installed" label and a
// Delete (confirmed) (spec 046, R10).
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ShieldOff, Settings } from "lucide-react";
import { useTranslation } from "react-i18next";
import type {
  EquipmentWithDetails,
  RecipeInfo,
  RecipeInstance,
  ZoneAggregatedData,
} from "../../types";
import { useEquipments } from "../../store/useEquipments";
import { useRecipes } from "../../store/useRecipes";
import { useAuth } from "../../store/useAuth";
import { apiErrorStatus, apiErrorText } from "../../lib/api-error";
import { instanceEquipmentNames, shortNameList } from "../../lib/recipe-form";
import { recipeName } from "../../lib/recipe-i18n";
import { instanceContextLine, instanceSummary, isInstanceInAlarm } from "../../lib/recipe-rows";
import { useIsMobile } from "../../hooks/useIsMobile";
import { BottomSheet } from "../dashboard/BottomSheet";
import { MarqueeName } from "../ui/MarqueeName";
import { Switch } from "../ui/Switch";
import { CountdownTimer, ModeCyclePill } from "./recipe-fields";
import { resolveCycle } from "./recipe-cycle";
import { DuplicateRecipeModal } from "./DuplicateRecipeModal";
import { RecipeIconTile } from "./RecipeIconTile";
import { RecipeJournal } from "./RecipeJournal";
import { RecipeSettings } from "./RecipeSettings";

/** How long a refusal stays under the row. */
const ERROR_MS = 5000;

export function RecipeInstanceRow({
  instance,
  recipe,
  zoneId,
  zoneEquipments,
  aggregate,
  variant = "row",
}: {
  instance: RecipeInstance;
  /** Undefined when the host no longer has the recipe. */
  recipe: RecipeInfo | undefined;
  zoneId: string;
  zoneEquipments: EquipmentWithDetails[];
  aggregate: ZoneAggregatedData | undefined;
  /** "child": one line inside a group of the same recipe (spec 198). */
  variant?: "row" | "child";
}) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language;
  const isMobile = useIsMobile();
  const equipments = useEquipments((s) => s.equipments);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const [showLog, setShowLog] = useState(false);
  const [toggling, setToggling] = useState(false);
  const [editing, setEditing] = useState(false);
  const [showDuplicate, setShowDuplicate] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  const refuse = (err: unknown) => {
    // Deleted meanwhile by another browser: the list is read again.
    if (apiErrorStatus(err) === 404) void useRecipes.getState().fetchInstances();
    setError(apiErrorText(err, t));
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setError(null), ERROR_MS);
  };

  // The instance is `enabled` in the saved home but cannot run without its recipe.
  // Until the first read of the recipes has succeeded, no recipe means "not read yet", not "not installed".
  const recipesLoaded = useRecipes((s) => s.recipesLoaded);
  const missing = recipe === undefined && recipesLoaded;
  const loadingRecipe = recipe === undefined && !recipesLoaded;
  const running = instance.enabled && !missing;

  const displayName = recipe ? recipeName(recipe, lang) : instance.recipeId;
  // What this instance acts on: the equipments of the recipe's first equipment slot.
  const equipmentNames = useMemo(
    () => (recipe ? instanceEquipmentNames(recipe, instance.params, equipments) : []),
    [recipe, instance.params, equipments],
  );
  const equipmentList = shortNameList(equipmentNames);

  const handleToggle = async () => {
    setToggling(true);
    try {
      if (instance.enabled) await useRecipes.getState().disableInstance(instance.id);
      else await useRecipes.getState().enableInstance(instance.id);
    } catch (err) {
      refuse(err);
    } finally {
      setToggling(false);
    }
  };

  const handleDelete = async () => {
    if (!window.confirm(t("recipes.deleteConfirm"))) return;
    try {
      await useRecipes.getState().deleteInstance(instance.id);
    } catch (err) {
      refuse(err);
    }
  };

  // The journal alone (spec 198): opening it closes the settings.
  const handleShowLog = () => {
    if (!showLog) setEditing(false);
    setShowLog(!showLog);
  };

  // Live pills, on the second line next to the context.
  const timerExpiresAt = instance.state?.timerExpiresAt;
  const showTimer = running && typeof timerExpiresAt === "string" && timerExpiresAt !== "";
  const showOverride = running && !!instance.state?.overrideMode;
  const cycleActions =
    recipe?.actions?.filter((a) => a.type === "cycle" && resolveCycle(instance, a) !== null) ?? [];
  const hasPills = showTimer || showOverride || cycleActions.length > 0;

  // The second line: "equipments, summary", red while in alarm (the words are the recipe's own).
  const alarm = !missing && isInstanceInAlarm(instance);
  const summary = running ? instanceSummary(instance) : "";
  const contextText = instanceContextLine(
    equipmentList.more > 0 ? `${equipmentList.text} +${equipmentList.more}` : equipmentList.text,
    summary,
  );
  // On hover, the whole equipment list, then the summary.
  const contextTitle = instanceContextLine(equipmentNames.join(", "), summary);
  const contextId = useId();
  // The row's opener gets focus back when the settings close.
  const openerRef = useRef<HTMLButtonElement>(null);

  const handleOpenSettings = () => {
    setShowLog(false);
    setEditing(true);
  };

  // The Settings button and the enable switch are the administrator's, as Sowel's `isAdmin`
  // (spec 077): a standard user reads the row, its journal and its pills, and acts on the pills.
  const settingsButton = isAdmin && recipe && (
    <button
      type="button"
      onClick={handleOpenSettings}
      className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-sm text-caption font-medium text-primary hover:bg-primary/8 transition-colors duration-150"
    >
      <Settings size={13} strokeWidth={1.5} aria-hidden="true" />
      {t("recipes.settings")}
    </button>
  );

  const pills = hasPills && (
    <span className="relative flex items-center gap-1.5 flex-shrink-0">
      {showTimer && <CountdownTimer expiresAt={timerExpiresAt} />}
      {showOverride && (
        <span
          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-full text-micro font-medium flex-shrink-0 bg-primary-light text-primary"
          title={t("recipes.overrideActive")}
        >
          <ShieldOff size={10} strokeWidth={2} />
          {t("recipes.overrideBadge")}
        </span>
      )}
      {recipe &&
        cycleActions.map((action) => (
          <ModeCyclePill
            key={action.id}
            instance={instance}
            recipe={recipe}
            action={action}
            lang={lang}
            sendAction={(id, name, payload) => useRecipes.getState().sendAction(id, name, payload)}
            // A taller hit area on a phone without changing the pill's look.
            className="relative after:absolute after:inset-x-0 after:-inset-y-2 after:content-[''] sm:after:hidden"
          />
        ))}
    </span>
  );

  // Names, count and summary in their own spans: the names truncate first and the count is never
  // cut from the names it counts.
  const contextSpans = contextText ? (
    <span className="flex min-w-0" title={contextTitle}>
      {equipmentList.text && <span className="truncate">{equipmentList.text}</span>}
      {equipmentList.more > 0 && (
        <span className="flex-shrink-0 whitespace-pre"> +{equipmentList.more}</span>
      )}
      {summary && (
        <span className="truncate flex-shrink-[0.5]">
          {equipmentList.text ? `, ${summary}` : summary}
        </span>
      )}
    </span>
  ) : null;

  // The recipe the host does not have: its label and a Delete.
  const notInstalled = missing && (
    <>
      <span className="text-error font-medium">{t("recipes.notInstalled")}</span>
      {isAdmin && (
        <button
          type="button"
          onClick={() => void handleDelete()}
          className="relative px-1.5 py-0.5 rounded-sm text-caption font-medium text-error hover:bg-border-light transition-colors duration-150"
        >
          {t("common.delete")}
        </button>
      )}
    </>
  );

  const toggle = isAdmin && (
    <Switch
      checked={running}
      onChange={() => void handleToggle()}
      disabled={toggling || missing || loadingRecipe}
      title={
        missing ? t("recipes.notInstalled") : running ? t("recipes.disable") : t("recipes.enable")
      }
      label={running ? t("recipes.disable") : t("recipes.enable")}
      // Above the stretched button, so it keeps its own click.
      className={`relative ${variant === "row" ? "col-start-3 row-start-1 row-span-2 justify-self-end" : ""}`}
    />
  );

  const open = showLog || editing;
  // The row opens through one real button whose ::after covers the whole row (equipment-row
  // pattern): no interactive element nests in another, and the switch and the pills, positioned
  // after it, stay clickable.
  const opener =
    "text-left min-w-0 cursor-pointer after:absolute after:inset-0 focus-visible:outline-none focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-primary";
  const rowSurface = `relative transition-colors duration-150 hover:bg-border-light/40 ${open ? "bg-border-light/40" : ""}`;
  // A child line lines its text up with the name of the group above it.
  const childIndent = "pl-[calc(1.1rem+32px+0.85rem)]";

  return (
    <div className={running ? "" : "opacity-50"} data-testid="recipe-row">
      {variant === "row" ? (
        <div
          className={`grid grid-cols-[32px_1fr_auto] gap-x-[0.85rem] gap-y-0.5 items-center px-[1.1rem] py-2 min-h-[52px] ${rowSurface}`}
        >
          <RecipeIconTile
            icon={recipe?.icon}
            enabled={running}
            alarm={alarm}
            className="row-span-2 self-center"
          />
          {/* The name owns line 1; a name too long scrolls once. */}
          <button
            type="button"
            ref={openerRef}
            aria-expanded={showLog}
            aria-describedby={contextText ? contextId : undefined}
            onClick={handleShowLog}
            className={`col-start-2 row-start-1 ${opener}`}
          >
            <MarqueeName text={displayName} className="text-body font-medium text-text" />
          </button>
          {toggle}
          <div
            className={`col-start-2 row-start-2 flex items-center gap-x-2 min-w-0 text-caption ${alarm ? "text-error font-medium" : "text-text-secondary"}`}
          >
            {contextSpans && (
              <span id={contextId} className="flex min-w-0">
                {contextSpans}
              </span>
            )}
            {notInstalled}
            {pills}
          </div>
        </div>
      ) : (
        <div
          className={`grid grid-cols-[1fr_auto] gap-x-[0.85rem] items-center pr-[1.1rem] ${childIndent} py-1 min-h-11 sm:min-h-9 ${rowSurface}`}
        >
          <div
            className={`flex items-center gap-x-2 min-w-0 text-small ${alarm ? "text-error font-medium" : "text-text-secondary"}`}
          >
            <button
              ref={openerRef}
              type="button"
              aria-expanded={showLog}
              onClick={handleShowLog}
              className={`flex ${opener}`}
            >
              {contextSpans ?? <span className="truncate">{displayName}</span>}
            </button>
            {notInstalled}
            {pills}
          </div>
          {toggle}
        </div>
      )}
      {error && (
        <p role="alert" className="px-[1.1rem] pb-2 text-caption text-error">
          {error}
        </p>
      )}

      {/* Journal: inline on a desktop, a bottom sheet on a phone. */}
      {showLog && !isMobile && (
        <div className={`pb-3 pr-[1.1rem] ${variant === "child" ? childIndent : "pl-[1.1rem]"}`}>
          <div className="bg-border-light/40 rounded-sm px-2.5 pt-1.5 pb-2">
            <RecipeJournal instanceId={instance.id} action={settingsButton} />
          </div>
        </div>
      )}
      <BottomSheet
        open={showLog && isMobile}
        onClose={() => setShowLog(false)}
        title={displayName}
        icon={<RecipeIconTile icon={recipe?.icon} enabled={running} alarm={alarm} />}
      >
        {/* The sheet names the instance: its second line under the title. */}
        {contextText && (
          <p className={`text-small -mt-1 mb-2 ${alarm ? "text-error" : "text-text-secondary"}`}>
            {contextText}
          </p>
        )}
        {showLog && isMobile && <RecipeJournal instanceId={instance.id} action={settingsButton} />}
      </BottomSheet>

      {/* Duplicate and settings: in document.body, so a disabled row's opacity does not reach
          them and nothing else paints over them. */}
      {showDuplicate &&
        recipe &&
        createPortal(
          <DuplicateRecipeModal
            instance={instance}
            recipe={recipe}
            sourceZoneId={zoneId}
            onClose={() => setShowDuplicate(false)}
          />,
          document.body,
        )}
      {editing && recipe && (
        <RecipeSettings
          instance={instance}
          recipe={recipe}
          zoneId={zoneId}
          zoneEquipments={zoneEquipments}
          aggregate={aggregate}
          context={contextText}
          alarm={alarm}
          onClose={() => setEditing(false)}
          onDuplicate={() => {
            // One window at a time: the duplicate one replaces the settings.
            setEditing(false);
            setShowDuplicate(true);
          }}
          returnFocus={openerRef}
        />
      )}
    </div>
  );
}
