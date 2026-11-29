// Ported from Sowel ui/src/components/recipes/RecipeIconTile.tsx (Sowel commit 5da84dc1, UI 1.87.0).
// Cut: Sowel's closed set of recipe icons (`lib/recipe-icons.ts`, twenty); Solite knows `Lightbulb`
// (its motion light) and falls back to `ChefHat` for any other name, as Sowel does for an unknown one.
import { createElement } from "react";
import { ChefHat, Lightbulb } from "lucide-react";
import { useTranslation } from "react-i18next";

/**
 * The 32 px icon of a recipe row (spec 198): the recipe's own icon, and a red
 * dot at the top right while an instance is in alarm (the mode-row pattern).
 */
export function RecipeIconTile({
  icon,
  enabled,
  alarm,
  className = "",
}: {
  icon: string | undefined;
  enabled: boolean;
  alarm: boolean;
  /** Grid placement from the caller. */
  className?: string;
}) {
  const { t } = useTranslation();
  return (
    <div
      className={`relative w-8 h-8 rounded-md flex items-center justify-center ${enabled ? "bg-primary/10" : "bg-background"} ${className}`}
    >
      {createElement(icon === "Lightbulb" ? Lightbulb : ChefHat, {
        size: 16,
        strokeWidth: 1.5,
        "aria-hidden": true,
        className: enabled ? "text-primary" : "text-text-tertiary",
      })}
      {alarm && (
        <span
          className="absolute -top-[3px] -right-[3px] w-2.5 h-2.5 rounded-full bg-error ring-2 ring-surface"
          role="img"
          aria-label={t("recipes.inAlarm")}
          title={t("recipes.inAlarm")}
        />
      )}
    </div>
  );
}
