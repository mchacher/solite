// Solite's replacement for Sowel's ui/src/i18n/index.ts (i18next, its language detector and
// 67 KB of locales): a `t()` over the two small dictionaries of `messages.ts`, with the same
// default export (`i18n.language`, `i18n.t`) so that Sowel's `lib/format.ts` and `lib/api-error.ts`
// are ported unchanged. The language of `localStorage["solite_language"]` first, else French when
// `navigator.language` starts with `fr`, English otherwise. `changeLanguage` (i18next's, spec 078)
// sets and stores the language and tells the listeners, which `useTranslation` uses to render
// the app again.
import { en, fr, type Messages } from "./messages";

export type Language = "en" | "fr";

export interface TOptions {
  /** Picks the `_one` or `_other` form of the key, and fills `{{count}}`. */
  count?: number;
  /** Shown when the key is unknown (then the key itself). */
  defaultValue?: string;
  [variable: string]: unknown;
}

export interface TFunction {
  (key: string, options?: TOptions): string;
}

const DICTIONARIES: Record<Language, Messages> = { en, fr };

let current: Language = "en";

/** The language kept in `localStorage["solite_language"]`, then the one the browser asks for. */
export function detectLanguage(): Language {
  try {
    const stored =
      typeof localStorage === "undefined" ? null : localStorage.getItem("solite_language");
    if (stored === "fr" || stored === "en") return stored;
  } catch {
    // storage blocked: fall back to the navigator
  }
  const asked = typeof navigator === "undefined" ? "" : (navigator.language ?? "");
  return asked.toLowerCase().startsWith("fr") ? "fr" : "en";
}

/** Sets the language and `<html lang>`. */
export function setLanguage(language: Language): void {
  current = language;
  if (typeof document !== "undefined" && document.documentElement) {
    document.documentElement.lang = language;
  }
}

const listeners = new Set<() => void>();

/** Calls `listener` after every `changeLanguage`; returns what stops it. */
export function subscribeLanguage(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

/** Sets the language, keeps it in `localStorage["solite_language"]` and tells the listeners. */
export function changeLanguage(language: Language): void {
  setLanguage(language);
  try {
    localStorage.setItem("solite_language", language);
  } catch {
    // storage blocked: the language holds for this page only
  }
  listeners.forEach((listener) => listener());
}

function interpolate(text: string, variables: Record<string, unknown>): string {
  return text.replace(/\{\{\s*(\w+)\s*\}\}/g, (whole, name: string) =>
    name in variables ? String(variables[name]) : whole,
  );
}

/** The text of a key: the plural form when `count` is given, `defaultValue`, then the key. */
export const t: TFunction = (key, options = {}) => {
  const { count, defaultValue, ...variables } = options;
  const table = DICTIONARIES[current];
  let text: string | undefined;
  if (typeof count === "number") {
    const form = new Intl.PluralRules(current).select(count);
    text = table[`${key}_${form}`] ?? table[`${key}_other`];
  }
  text ??= table[key];
  return interpolate(
    text ?? defaultValue ?? key,
    typeof count === "number" ? { ...variables, count } : variables,
  );
};

const i18n = {
  get language(): Language {
    return current;
  },
  t,
  changeLanguage: (language: string): void => {
    if (language === "en" || language === "fr") changeLanguage(language);
  },
  /** i18next's `getFixedT`, for Sowel's `formatRelativeTime`: the one `t` whatever the language. */
  getFixedT: (...languages: string[]): TFunction => {
    void languages;
    return t;
  },
};

setLanguage(detectLanguage());

export default i18n;
