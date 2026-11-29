// Ported from Sowel ui/src/lib/settings-tab.test.ts (Sowel commit ac08a331), cut to two tabs.
import { describe, it, expect } from "vitest";
import { initialSettingsTab, revealScrollLeft } from "./settings-tab";

describe("initialSettingsTab", () => {
  it("opens the tab the link names", () => {
    expect(initialSettingsTab("system")).toBe("system");
    expect(initialSettingsTab("general")).toBe("general");
  });

  it("opens General for an unknown, an empty or an absent param", () => {
    expect(initialSettingsTab("nonsense")).toBe("general");
    expect(initialSettingsTab("")).toBe("general");
    expect(initialSettingsTab(null)).toBe("general");
  });
});

describe("revealScrollLeft", () => {
  it("leaves the bar alone when the tab is already in view", () => {
    expect(revealScrollLeft(0, 390, 16, 70, 16)).toBeNull();
  });

  it("scrolls right just enough to show a tab past the edge, padding kept", () => {
    expect(revealScrollLeft(0, 390, 360, 110, 16)).toBe(96);
  });

  it("scrolls back left to a tab hidden on the left, never below zero", () => {
    expect(revealScrollLeft(200, 390, 100, 70, 16)).toBe(84);
    expect(revealScrollLeft(200, 390, 10, 70, 16)).toBe(0);
  });
});
