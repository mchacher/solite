import { describe, expect, it } from "vitest";
import { dictionaries } from "../wifi/texts";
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

  it("has the menu, the pill and the overlay in both languages", () => {
    for (const key of [
      "nav.house",
      "nav.sowel",
      "nav.version",
      "nav.resources",
      "nav.group.property",
      "nav.group.connections",
      "nav.group.system",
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

// Spec 069, R5: the same rule for every message the zone page, the equipment rows, the pills, the
// zone tree, the equipment and device lists and pages use (in practice, every message).
describe("every message", () => {
  for (const [name, messages] of [
    ["English", en],
    ["French", fr],
  ] as const) {
    it(`${name} has no middle dot and no em dash`, () => {
      const bad = Object.keys(messages).filter((key) => /[\u00b7\u2014]/.test(messages[key]!));
      expect(bad).toEqual([]);
    });
  }

  it("has the keys of the zone page and its rows in both languages", () => {
    for (const key of [
      "equipments.noEquipments",
      "equipments.noEquipmentsMessage",
      "zones.empty.title",
      "zones.empty.message",
      "app.openTopology",
      "app.toggleZone",
      "controls.open",
      "controls.close",
      "controls.stop",
      "controls.openedAt",
      "thermostat.target",
      "thermostat.setpointDown",
      "thermostat.setpointUp",
      "setpoint.failed",
    ]) {
      expect(en[key], key).toBeTruthy();
      expect(fr[key], key).toBeTruthy();
    }
  });
});

// Spec 070, R6: the texts of a zone's recipes (the Behaviours panel, the rows, the settings).
describe("messages of a zone's recipes", () => {
  for (const [name, messages] of [
    ["English", en],
    ["French", fr],
  ] as const) {
    it(`${name} has no middle dot and no em dash in the recipes, behaviors and recipeSettings keys`, () => {
      const keys = Object.keys(messages).filter((key) =>
        ["recipes.", "behaviors.", "recipeSettings."].some((prefix) => key.startsWith(prefix)),
      );
      expect(keys.length).toBeGreaterThan(25);
      expect(keys.filter((key) => /[\u00b7\u2014]/.test(messages[key]!))).toEqual([]);
    });
  }
});

// Spec 071: the texts of a zone's modes (the slice, its rows and its editor).
describe("messages of a zone's modes", () => {
  for (const [name, messages] of [
    ["English", en],
    ["French", fr],
  ] as const) {
    it(`${name} has the slice's keys, with no middle dot and no em dash`, () => {
      const keys = Object.keys(messages).filter((key) => key.startsWith("modes."));
      for (const key of [
        "modes.activeCount_other",
        "modes.actionCount_one",
        "modes.globallyActive",
        "modes.addImpact",
        "modes.noImpacts",
        "modes.actionType.order",
        "modes.form.selectEquipment",
      ]) {
        expect(messages[key], key).toBeTruthy();
      }
      expect(keys.filter((key) => /[·—]/.test(messages[key]!))).toEqual([]);
    });
  }
});

// Spec 075: the dashboard's texts (Sowel's keys), no middle dot, no em dash, no ellipsis character.
describe("the dashboard's texts", () => {
  for (const [name, messages] of [
    ["English", en],
    ["French", fr],
  ] as const) {
    it(`${name} has them, with none of the forbidden characters`, () => {
      const keys = Object.keys(messages).filter(
        (key) => key.startsWith("dashboard.") || key === "nav.dashboard",
      );
      expect(keys.length).toBeGreaterThan(20);
      expect(keys.filter((key) => /[\u00b7\u2014\u2026]/.test(messages[key]!))).toEqual([]);
      expect(messages["nav.dashboard"]).toBeTruthy();
    });
  }
});

describe("the Preferences card keys (spec 078)", () => {
  const KEYS = [
    "settings.preferences",
    "settings.language",
    "settings.languageEn",
    "settings.languageFr",
    "settings.theme",
    "settings.themeLight",
    "settings.themeSystem",
    "settings.themeDark",
  ];
  it("are in both languages, with no middle dot or em dash", () => {
    for (const messages of [en, fr]) {
      for (const key of KEYS) expect(messages[key], key).toBeTruthy();
      expect(KEYS.filter((key) => /[·—]/.test(messages[key]!))).toEqual([]);
    }
  });
});

// Spec 103, R5: the interface calls the device "Solite", never "boîtier" nor "box" (the setup
// page's texts included).
describe("the device's name", () => {
  const all: [string, Record<string, string>][] = [
    ["English", en],
    ["French", fr],
    ["setup page, English", dictionaries.en],
    ["setup page, French", dictionaries.fr],
  ];
  for (const [name, messages] of all) {
    it(`${name} never says "boîtier" or "box"`, () => {
      const bad = Object.entries(messages)
        .filter(([, text]) => /bo[iî]tier|\bbox\b/i.test(text))
        .map(([key]) => key);
      expect(bad).toEqual([]);
    });
  }
});
