import { describe, expect, it } from "vitest";
import { en, fr } from "./messages";

// Spec 068, R7: no middle dot (U+00B7) and no em dash (U+2014) in the texts of Settings, Backup,
// the overlay and the pills.
const PREFIXES = [
  "settings.",
  "resources.",
  "supervisor.",
  "update.",
  "backup.",
  "restart.",
  "sowel.",
  "factoryReset.",
];

describe("messages of the Settings pages", () => {
  for (const [name, messages] of [
    ["English", en],
    ["French", fr],
  ] as const) {
    it(`${name} has no middle dot and no em dash`, () => {
      const keys = Object.keys(messages).filter((key) =>
        PREFIXES.some((prefix) => key.startsWith(prefix)),
      );
      expect(keys.length).toBeGreaterThan(50);
      const bad = keys.filter((key) => /[·—]/.test(messages[key]!));
      expect(bad).toEqual([]);
    });
  }

  it("has the tabs, the pill and the overlay in both languages", () => {
    for (const key of [
      "settings.tabs.general",
      "settings.tabs.system",
      "update.pill.title",
      "update.overlayTitle",
      "update.failedTitle",
      "backup.title",
      "nav.backup",
    ]) {
      expect(en[key], key).toBeTruthy();
      expect(fr[key], key).toBeTruthy();
    }
  });
});
