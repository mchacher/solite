import { cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { asStandardUser, mockApi, resetStores, zone } from "../../test-utils";
import { useZones } from "../../store/useZones";
import { ROOT_ZONE_ID } from "../../zones";
import { TopBar } from "./TopBar";

// The link indicator shows after 3 s of a degraded link: forced here, so the test does not wait.
vi.mock("../../hooks/useTopBarState", async (importActual) => ({
  ...(await importActual<typeof import("../../hooks/useTopBarState")>()),
  useLinkDegraded: () => ({ shown: true, disconnected: true }),
}));

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
});

describe("TopBar, the right-hand group", () => {
  it("draws the link indicator before the update pill, in a hit-group (as Sowel's header)", async () => {
    mockApi({
      "GET /api/v1/system/version": {
        body: { current: "0.10.0", latest: "0.11.0", updateAvailable: true, releaseUrl: null },
      },
    });
    useZones.setState({ tree: [zone(ROOT_ZONE_ID, "Home")] });
    render(<TopBar onMenu={() => {}} zoneId={null} page={null} />);
    const pill = await screen.findByRole("link", { name: "1 update available" });
    const status = screen.getByRole("status");
    expect(status.compareDocumentPosition(pill) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(pill.className).toContain("hit-44");
    expect(pill.parentElement!.className).toContain("hit-group");
  });

  it("a standard user (spec 077): no update pill, and no read of the version", async () => {
    asStandardUser();
    const api = mockApi({
      "GET /api/v1/system/version": {
        body: { current: "0.10.0", latest: "0.11.0", updateAvailable: true, releaseUrl: null },
      },
    });
    useZones.setState({ tree: [zone(ROOT_ZONE_ID, "Home")] });
    render(<TopBar onMenu={() => {}} zoneId={null} page={null} />);
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole("link", { name: "1 update available" })).toBeNull();
    expect(api.count("GET /api/v1/system/version")).toBe(0);
  });
});
