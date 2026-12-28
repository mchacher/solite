import fixtureText from "../../../crates/core/tests/fixtures/binding-plans.json?raw";
import { describe, expect, it } from "vitest";
import type { DeviceWithData } from "../api/devices";
import {
  DATA_CATEGORY_ALIASES,
  ORDER_CATEGORY_ALIASES,
  RELEVANT_DATA,
  RELEVANT_ORDERS,
  STANDARD_ALIASES,
  TYPE_CATEGORY_ALIASES,
  computeBindingPlan,
  isRelevantData,
  isRelevantOrder,
  resolveAlias,
} from "../components/equipments/bindingUtils";
import {
  CANDIDATE_BASED_TYPES,
  ONE_OUTPUT_TYPES,
  computeBindingCandidates,
} from "./binding-candidates";
import type { EquipmentType } from "../types";

// The examples the core and the interface share (spec 123 R1), written by
// `crates/core/tests/binding_plans.rs`: the interface's rules and plans must be the file's.

interface Point {
  key: string;
  category?: string;
  type: string;
}

interface Rule {
  type: EquipmentType;
  candidateBased: boolean;
  oneOutput: boolean;
  data: string[];
  orders: string[];
  dataAliases: Record<string, string>;
  booleanAliases: Record<string, string>;
  orderAliases: Record<string, string>;
  keyAliases: Record<string, string>;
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

/** A key no table knows. */
const PROBE = "~probe";

/** Every category, key and alias of the file and of the interface's tables. */
const words = (() => {
  const found = new Set<string>();
  const walk = (value: unknown) => {
    if (typeof value === "string") found.add(value);
    else if (value instanceof Set || Array.isArray(value)) value.forEach(walk);
    else if (value && typeof value === "object") {
      for (const [key, inner] of Object.entries(value)) {
        found.add(key);
        walk(inner);
      }
    }
  };
  walk([
    fixture.rules,
    RELEVANT_DATA,
    RELEVANT_ORDERS,
    STANDARD_ALIASES,
    TYPE_CATEGORY_ALIASES,
    DATA_CATEGORY_ALIASES,
    ORDER_CATEGORY_ALIASES,
  ]);
  found.delete("*");
  return [...found].sort();
})();

function rule(type: EquipmentType): Rule {
  const aliases = (resolve: (word: string) => string, unchanged: (word: string) => string) =>
    Object.fromEntries(
      words.flatMap((word) => {
        const alias = resolve(word);
        return alias === unchanged(word) ? [] : [[word, alias]];
      }),
    );
  const byData = (valueType: string) =>
    aliases(
      (word) => resolveAlias(PROBE, type, DATA_CATEGORY_ALIASES, word, valueType),
      () => PROBE,
    );
  const dataAliases = byData("text");
  return {
    type,
    candidateBased: CANDIDATE_BASED_TYPES.has(type),
    oneOutput: ONE_OUTPUT_TYPES.has(type),
    data: words.filter((word) => isRelevantData(word, type)),
    orders: isRelevantOrder(PROBE, type)
      ? ["*"]
      : words.filter((word) => isRelevantOrder(word, type)),
    dataAliases,
    booleanAliases: Object.fromEntries(
      Object.entries(byData("boolean")).filter(([word, alias]) => dataAliases[word] !== alias),
    ),
    orderAliases: aliases(
      (word) => resolveAlias(PROBE, type, ORDER_CATEGORY_ALIASES, word),
      () => PROBE,
    ),
    keyAliases: aliases(
      (word) => resolveAlias(word, type),
      (word) => word,
    ),
  };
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
  it("has rules for the same types", () => {
    const own = new Set<string>([
      ...Object.keys(RELEVANT_DATA),
      ...Object.keys(RELEVANT_ORDERS),
      ...CANDIDATE_BASED_TYPES,
      ...ONE_OUTPUT_TYPES,
    ]);
    expect([...own].sort()).toEqual([...types].sort());
  });

  it("gives every type with rules a binding", () => {
    const bare = types.filter(
      (type) => !plans().some((p) => p.type === type && p.data.length + p.orders.length > 0),
    );
    expect(bare).toEqual([]);
  });

  it("has the interface's rules", () => {
    expect(differences(types.map(rule), fixture.rules, (r) => `rules of type ${r.type}`)).toEqual(
      [],
    );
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
