import { describe, expect, it } from "vitest";
import { recipeInstance } from "../test-utils";
import {
  groupZoneInstances,
  instanceContextLine,
  instanceSummary,
  isInstanceInAlarm,
} from "./recipe-rows";

const of = (id: string, recipeId: string) => recipeInstance(id, { zone: "z" }, { recipeId });

describe("groupZoneInstances", () => {
  it("makes one group where the first instance of a recipe was, and a single for the other", () => {
    const blocks = groupZoneInstances([of("a", "motion"), of("b", "watch"), of("c", "motion")]);
    expect(blocks).toHaveLength(2);
    expect(blocks[0]).toMatchObject({ kind: "group", recipeId: "motion" });
    expect(blocks[0].kind === "group" && blocks[0].instances.map((i) => i.id)).toEqual(["a", "c"]);
    expect(blocks[1]).toMatchObject({ kind: "single" });
  });
});

describe("isInstanceInAlarm", () => {
  it("is true for an enabled instance in alarm, false for a disabled one", () => {
    const state = { alarm: true };
    expect(isInstanceInAlarm(recipeInstance("a", {}, { state }))).toBe(true);
    expect(isInstanceInAlarm(recipeInstance("a", {}, { state, enabled: false }))).toBe(false);
  });
});

describe("instanceContextLine", () => {
  it("joins the equipments and the summary with a comma, or gives the equipments alone", () => {
    expect(instanceContextLine("Lampe", "Porte ouverte")).toBe("Lampe, Porte ouverte");
    expect(instanceContextLine("Lampe", "")).toBe("Lampe");
    expect(instanceContextLine("", "Porte ouverte")).toBe("Porte ouverte");
  });

  it("reads the summary from the instance state, empty when there is none", () => {
    expect(instanceSummary(recipeInstance("a", {}, { state: { summary: "Ouverte" } }))).toBe(
      "Ouverte",
    );
    expect(instanceSummary(recipeInstance("a", {}))).toBe("");
  });
});
