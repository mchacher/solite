import { afterEach, describe, expect, it, vi } from "vitest";
import i18n, { detectLanguage, setLanguage, subscribeLanguage, t } from "./index";

afterEach(() => {
  vi.restoreAllMocks();
  setLanguage("en");
});

describe("t()", () => {
  it("gives a key in English and in French, and an unknown key as itself", () => {
    setLanguage("en");
    expect(t("controls.turnOn")).toBe("Turn on");
    setLanguage("fr");
    expect(t("controls.turnOn")).toBe("Allumer");
    expect(t("no.such.key")).toBe("no.such.key");
  });

  it("chooses the plural form by the count, in each language", () => {
    setLanguage("en");
    expect(t("zone.lead.lightsOn", { count: 1 })).toBe("1 light on");
    expect(t("zone.lead.lightsOn", { count: 3 })).toBe("3 lights on");
    setLanguage("fr");
    expect(t("zone.lead.lightsOn", { count: 1 })).toBe("1 lumière allumée");
    expect(t("zone.lead.lightsOn", { count: 3 })).toBe("3 lumières allumées");
  });

  it("fills {{name}}, and falls back to defaultValue (also interpolated) then to the key", () => {
    expect(t("zones.aggregate.offline", { names: "Garage light" })).toBe("Offline: Garage light");
    expect(t("unknown.key", { defaultValue: "{{count}} thing", count: 2 })).toBe("2 thing");
    expect(t("unknown.key", { defaultValue: "fallback" })).toBe("fallback");
  });

  it("is French for a French browser, and <html lang> follows", () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    expect(detectLanguage()).toBe("fr");
    setLanguage(detectLanguage());
    expect(i18n.language).toBe("fr");
    expect(document.documentElement.lang).toBe("fr");
    expect(t("app.noRoom")).toBe("Aucune pièce : créez-en une dans la page Topologie");
    vi.spyOn(navigator, "language", "get").mockReturnValue("de-DE");
    expect(detectLanguage()).toBe("en");
  });
});

describe("detectLanguage and the stored language", () => {
  afterEach(() => localStorage.removeItem("solite_language"));

  it("reads localStorage solite_language before the navigator", () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("de-DE");
    localStorage.setItem("solite_language", "fr");
    expect(detectLanguage()).toBe("fr");
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    localStorage.setItem("solite_language", "en");
    expect(detectLanguage()).toBe("en");
  });

  it("ignores an unknown stored value and falls back to the navigator", () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    localStorage.setItem("solite_language", "xx");
    expect(detectLanguage()).toBe("fr");
  });

  it("falls back to the navigator when the storage throws", () => {
    vi.spyOn(navigator, "language", "get").mockReturnValue("fr-FR");
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(detectLanguage()).toBe("fr");
  });
});

describe("spec 018 keys", () => {
  it("has every key of the Topology and Equipments pages in French and in English", async () => {
    const { en, fr } = await import("./messages");
    const keys = Object.keys(en).filter((k) =>
      /^(zones\.|equipments\.|deviceSelector\.|nav\.|common\.(back|create|creating|saving|retry|edit|delete|close|optional)$|dashboard\.unknownZone$|devices\.filterPlaceholder$)/.test(
        k,
      ),
    );
    expect(keys.length).toBeGreaterThan(60);
    for (const key of keys) expect(fr[key], key).toBeTruthy();
    for (const key of Object.keys(fr)) expect(en[key], key).toBeTruthy();
  });
});

describe("changeLanguage (spec 078)", () => {
  afterEach(() => localStorage.removeItem("solite_language"));

  it("switches t(), stores solite_language and tells the listeners", () => {
    const heard = vi.fn();
    const stop = subscribeLanguage(heard);
    setLanguage("fr");
    i18n.changeLanguage("en");
    expect(t("controls.turnOn")).toBe("Turn on");
    expect(localStorage.getItem("solite_language")).toBe("en");
    expect(document.documentElement.lang).toBe("en");
    expect(heard).toHaveBeenCalledTimes(1);
    i18n.changeLanguage("fr");
    expect(t("controls.turnOn")).toBe("Allumer");
    expect(heard).toHaveBeenCalledTimes(2);
    stop();
    i18n.changeLanguage("en");
    expect(heard).toHaveBeenCalledTimes(2);
  });

  it("ignores a language the box does not have", () => {
    const heard = vi.fn();
    const stop = subscribeLanguage(heard);
    i18n.changeLanguage("de");
    expect(i18n.language).toBe("en");
    expect(heard).not.toHaveBeenCalled();
    stop();
  });
});
