import { cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flattenZones } from "../../zones";
import { zone } from "../../test-utils";
import { ZoneTree } from "./ZoneTree";

// Root > Garage > Workshop > Bench, Root > House.
const tree = () => [
  zone("root", "Home", [
    zone(
      "garage",
      "Garage",
      [zone("workshop", "Workshop", [zone("bench", "Bench", [], "workshop")], "garage")],
      "root",
    ),
    zone("house", "House", [], "root"),
  ]),
];

const names = () => screen.getAllByRole("link").map((l) => l.textContent);

beforeEach(() => {
  window.location.hash = "";
});
afterEach(cleanup);

describe("ZoneTree (spec 069, R4)", () => {
  it("shows the root open, the zones below it folded, with a chevron on the ones that have children", () => {
    render(<ZoneTree zones={flattenZones(tree())} activeId={null} />);
    expect(names()).toEqual(["Home", "Garage", "House"]);
    // Garage has children (a chevron button), House has none (an empty one).
    expect(screen.getByRole("button", { name: "Show or hide the rooms of Garage" })).toBeTruthy();
    expect(
      screen
        .getByRole("button", { name: "Show or hide the rooms of House" })
        .getAttribute("aria-expanded"),
    ).toBeNull();
  });

  it("a click on a chevron unfolds and folds the branch", () => {
    render(<ZoneTree zones={flattenZones(tree())} activeId={null} />);
    const chevron = screen.getByRole("button", { name: "Show or hide the rooms of Garage" });
    expect(chevron.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(chevron);
    expect(names()).toEqual(["Home", "Garage", "Workshop", "House"]);
    expect(chevron.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(chevron);
    expect(names()).toEqual(["Home", "Garage", "House"]);
    // The click on the chevron does not change the room.
    expect(window.location.hash).toBe("");
  });

  it("opens the branch of the active zone, from the first draw", () => {
    render(<ZoneTree zones={flattenZones(tree())} activeId="bench" />);
    expect(names()).toEqual(["Home", "Garage", "Workshop", "Bench", "House"]);
    expect(screen.getByText("Bench").closest("a")!.getAttribute("aria-current")).toBe("page");
  });

  it("opens a folded branch when the active zone moves into it", () => {
    const zones = flattenZones(tree());
    const { rerender } = render(<ZoneTree zones={zones} activeId="house" />);
    expect(names()).toEqual(["Home", "Garage", "House"]);
    rerender(<ZoneTree zones={zones} activeId="workshop" />);
    // Garage unfolds to show Workshop, and the active Workshop shows its own children.
    expect(names()).toEqual(["Home", "Garage", "Workshop", "Bench", "House"]);
  });

  it("a click on a zone sets the hash and calls onPick", () => {
    const onPick = vi.fn();
    render(<ZoneTree zones={flattenZones(tree())} activeId={null} onPick={onPick} />);
    fireEvent.click(screen.getByText("House"));
    expect(window.location.hash).toBe("#/zone/house");
    expect(onPick).toHaveBeenCalledTimes(1);
  });

  it("a tree of one root only: the root alone, no chevron", () => {
    render(<ZoneTree zones={flattenZones([zone("root", "Home")])} activeId="root" />);
    expect(names()).toEqual(["Home"]);
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("ZoneTree, root name and empty state", () => {
  it("labels the root with the root zone's name", () => {
    render(<ZoneTree zones={flattenZones([zone("root", "Annex")])} activeId={null} />);
    expect(names()).toEqual(["Annex"]);
  });

  it("shows Sowel's caption, in tertiary text, when there is no zone", () => {
    render(<ZoneTree zones={[]} activeId={null} />);
    const caption = screen.getByText(/No zones yet/);
    expect(caption.className).toContain("text-caption");
    expect(caption.className).toContain("text-text-tertiary");
    expect(screen.queryAllByRole("link")).toEqual([]);
  });
});
