import { cleanup, render } from "@testing-library/preact";
import { afterEach, describe, expect, it } from "vitest";
import { aggregate } from "../../test-utils";
import { ZoneAggregationPills } from "./ZoneAggregationPills";

afterEach(cleanup);

const text = (container: Element) =>
  (container.textContent ?? "").replace(new RegExp("[\\u202f\\u00a0]", "g"), " ");

describe("ZoneAggregationPills, the shutter pill (spec 069, R1)", () => {
  it("shows open/total and the average position, separated by a comma, with no middle dot", () => {
    const { container } = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({ shuttersTotal: 2, shuttersOpen: 1, averageShutterPosition: 40 })}
      />,
    );
    expect(text(container)).toContain("1/2, 40%");
    expect(text(container)).not.toMatch(/[·—]/);
  });

  it("says Open or Closed at the ends of the travel", () => {
    const open = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({ shuttersTotal: 2, shuttersOpen: 2, averageShutterPosition: 100 })}
      />,
    );
    expect(text(open.container)).toContain("2/2, Open");
    cleanup();
    const closed = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({ shuttersTotal: 1, shuttersOpen: 0, averageShutterPosition: 0 })}
      />,
    );
    expect(text(closed.container)).toContain("0/1, Closed");
  });

  it("has no shutter pill for a room without shutters", () => {
    const { container } = render(
      <ZoneAggregationPills zoneId="z" data={aggregate({ lightsTotal: 1, lightsOn: 1 })} />,
    );
    expect(container.querySelector("svg rect")).toBeNull(); // the shutter icon is drawn with rects
  });

  it("joins the motion label and its duration with a comma", () => {
    const { container } = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({
          motionSensors: 1,
          motion: false,
          motionSince: new Date(Date.now() - 5 * 60_000).toISOString(),
        })}
      />,
    );
    expect(text(container)).toMatch(/Calm, /);
    expect(text(container)).not.toMatch(/[·—]/);
  });
});

describe("ZoneAggregationPills, the water-valve pill (spec 084)", () => {
  it("shows open of total, 1/2 for two valves of which one is open", () => {
    const { container } = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({ waterValvesTotal: 2, waterValvesOpen: 1 })}
      />,
    );
    expect(text(container)).toContain("1/2");
    expect(text(container)).not.toMatch(/[·—]/);
  });

  it("shows 0/1 for a valve that is closed, and no pill without a valve", () => {
    const closed = render(
      <ZoneAggregationPills
        zoneId="z"
        data={aggregate({ waterValvesTotal: 1, waterValvesOpen: 0 })}
      />,
    );
    expect(text(closed.container)).toContain("0/1");
    cleanup();
    const none = render(<ZoneAggregationPills zoneId="z" data={aggregate({ temperature: 20 })} />);
    expect(text(none.container)).not.toContain("/");
  });
});

describe("ZoneAggregationPills, the doors pill (spec 091)", () => {
  it("shows the open doors of the total, and nothing with no door", () => {
    const { container } = render(
      <ZoneAggregationPills zoneId="z" data={aggregate({ doorsTotal: 2, doorsOpen: 1 })} />,
    );
    expect(text(container)).toContain("1/2");
    cleanup();
    const none = render(
      <ZoneAggregationPills zoneId="z" data={aggregate({ doorsTotal: 0, doorsOpen: 0 })} />,
    );
    expect(text(none.container)).not.toMatch(/\d\/\d/);
  });
});
