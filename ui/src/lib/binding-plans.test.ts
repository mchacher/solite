import fixtureText from "../../../crates/core/tests/fixtures/binding-plans.json?raw";
import { describe, expect, it } from "vitest";
import type { DeviceWithData } from "../api/devices";
import { computeBindingPlan } from "../components/equipments/bindingUtils";
import { computeBindingCandidates } from "./binding-candidates";
import { CONTRACT_TYPES, resolveAlias } from "./equipment-contracts";
import type { EquipmentType } from "../types";

// The examples the core and the interface share (spec 123 R1), written by
// `crates/core/tests/binding_plans.rs`: the interface's rules and plans must be the file's.

interface Point {
  key: string;
  category?: string;
  type: string;
}

/** The alias each data and order of the box's catalogue takes on a type, by `key (category)`. */
interface Rule {
  type: EquipmentType;
  data: Record<string, string>;
  orders: Record<string, string>;
}

interface Plan {
  device: string;
  type: EquipmentType;
  channel?: string;
  data: [string, string][];
  orders: [string, string][];
}

const fixture = JSON.parse(fixtureText) as {
  devices: { name: string; data: Point[]; orders: Point[] }[];
  rules: Rule[];
  plans: Plan[];
};

const types = fixture.rules.map((r) => r.type);

/** The rule the interface gives for the same points. */
function rule({ type, data, orders }: Rule): Rule {
  const aliases = (points: Record<string, string>, side: "data" | "orders") =>
    Object.fromEntries(
      Object.keys(points).map((point) => {
        const [, key, category] = /^(\w+) \((\w+)\)$/.exec(point) ?? [];
        return [point, resolveAlias(key, type, side, category)];
      }),
    );
  return { type, data: aliases(data, "data"), orders: aliases(orders, "orders") };
}

/** A device of the file as the API serves it, its ids derived from the positions. */
const served = ({ name, data, orders }: (typeof fixture.devices)[number]) =>
  ({
    id: name,
    name,
    data: data.map((d, i) => ({ ...d, id: `${name}#data${i}` })),
    orders: orders.map((o, i) => ({ ...o, id: `${name}#order${i}` })),
  }) as unknown as DeviceWithData;

function plans(): Plan[] {
  return fixture.devices.map(served).flatMap((device) =>
    types.flatMap((type) => {
      const found = computeBindingCandidates(type, device.data ?? [], device.orders ?? []);
      const channels = found.length > 1 ? found.map((c) => c.id) : [undefined];
      return channels.map((channel) => {
        const planned = computeBindingPlan(
          [device],
          type,
          channel === undefined ? undefined : { [device.id]: channel },
        );
        const of = (kind: "data" | "order") =>
          planned.filter((b) => b.kind === kind).map((b): [string, string] => [b.key, b.alias]);
        return { device: device.name, type, channel, data: of("data"), orders: of("order") };
      });
    }),
  );
}

/** Every difference between two lists of items told apart by a label, field by field. */
function differences<T extends object>(
  built: readonly T[],
  held: readonly T[],
  label: (item: T) => string,
): string[] {
  const mine = new Map(built.map((item) => [label(item), item]));
  const theirs = new Map(held.map((item) => [label(item), item]));
  const shown = (value: unknown) =>
    JSON.stringify(value, (_, inner: unknown) =>
      inner && typeof inner === "object" && !Array.isArray(inner)
        ? Object.fromEntries(Object.entries(inner).sort(([a], [b]) => (a < b ? -1 : 1)))
        : inner,
    );
  return [...new Set([...mine.keys(), ...theirs.keys()])].flatMap((name) => {
    const here = mine.get(name) as Record<string, unknown> | undefined;
    const there = theirs.get(name) as Record<string, unknown> | undefined;
    if (!here || !there) return [`${name}: only in ${here ? "the interface" : "the file"}`];
    return Object.keys(here)
      .filter((field) => field !== "channel" && shown(here[field]) !== shown(there[field]))
      .map(
        (field) =>
          `${name}, ${field}: interface ${shown(here[field])}, file ${shown(there[field])}`,
      );
  });
}

describe("the shared examples", () => {
  it("has contracts for the same types", () => {
    expect([...CONTRACT_TYPES].sort()).toEqual([...types].sort());
  });

  it("gives every type with rules a binding", () => {
    const bare = types.filter(
      (type) => !plans().some((p) => p.type === type && p.data.length + p.orders.length > 0),
    );
    expect(bare).toEqual([]);
  });

  it("has the interface's rules", () => {
    expect(
      differences(fixture.rules.map(rule), fixture.rules, (r) => `rules of type ${r.type}`),
    ).toEqual([]);
  });

  it("has the interface's plans", () => {
    expect(
      differences(
        plans(),
        fixture.plans,
        (p) => `device ${p.device}, type ${p.type}, channel ${p.channel ?? "-"}`,
      ),
    ).toEqual([]);
  });
});
