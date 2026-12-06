import { cleanup, render, screen } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores } from "../../test-utils";
import { SowelPage } from "./SowelPage";

afterEach(() => {
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe("SowelPage (spec 073, R2)", () => {
  it("is titled Sowel and shows the Link with Sowel card", async () => {
    mockApi({
      "GET /api/v1/system/sowel": {
        body: {
          attached: false,
          name: null,
          url: null,
          attachedAt: null,
          boxAddress: null,
          boxName: null,
          connected: false,
        },
      },
    });
    render(<SowelPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Sowel" })).toBeTruthy();
    expect(await screen.findByRole("heading", { level: 2, name: "Link with Sowel" })).toBeTruthy();
  });
});
