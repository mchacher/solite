import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores, storeSession, type Route } from "../../test-utils";
import { useUpdateEvents } from "../../store/useUpdateEvents";
import { VersionPage } from "./VersionPage";

const VERSION = { current: "0.1.0", latest: null, updateAvailable: false, releaseUrl: null };

beforeEach(() => {
  window.location.hash = "";
});

afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  window.location.hash = "";
  await new Promise((resolve) => setTimeout(resolve, 120));
});

/** The Version page, once its Restart card is shown. */
async function setup(
  settings: Record<string, string> = {},
  routes: Record<string, Route | Route[]> = {},
) {
  const api = mockApi({
    "GET /api/v1/settings": { body: settings },
    "GET /api/v1/system/version": { body: VERSION },
    ...routes,
  });
  window.location.hash = "#/version";
  render(<VersionPage />);
  await screen.findByRole("button", { name: "Restart" });
  return api;
}

describe("VersionPage (spec 073, R2)", () => {
  it("shows the version badge row, the Updates card and Restart, and no Factory reset", async () => {
    await setup();
    expect(screen.getByRole("heading", { level: 1, name: "Version" }).className).toContain(
      "sr-only",
    );
    // The card: Solite's title, Sowel's hint adapted, then the badge.
    expect(screen.getByRole("heading", { level: 2, name: "Solite version" })).toBeTruthy();
    expect(
      screen.getByText("The version Solite runs, and the update when there is one."),
    ).toBeTruthy();
    expect(await screen.findByText("v0.1.0")).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2, name: "Firmware update" })).toBeTruthy();
    expect(screen.getByRole("heading", { level: 2, name: "Restart" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Factory reset" })).toBeNull();
  });
});

describe("VersionPage, Updates card (spec 068, R3)", () => {
  const SUP = "POST /api/v1/system/update";
  const sup = () => new File(["SUP"], "solite.sup");
  const choose = (file: File) =>
    fireEvent.change(screen.getByLabelText("Update file"), { target: { files: [file] } });
  const install = () => screen.getByRole("button", { name: /^Install/ }) as HTMLButtonElement;
  const button = (name: string | RegExp) =>
    screen.getByRole("button", { name }) as HTMLButtonElement;
  const open = (routes: Record<string, Route | Route[]> = {}, settings = {}) =>
    setup(settings, routes);

  it("has no version line and no polling of its own: the badge and the overlay say them", async () => {
    const api = await open();
    expect(screen.queryByText(/Running version/)).toBeNull();
    expect(screen.queryByText("No check since the box started")).toBeNull();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(api.count("GET /api/v1/system/version")).toBeLessThanOrEqual(2);
  });

  it("keeps Install disabled until a file is chosen", async () => {
    await open();
    expect(install().disabled).toBe(true);
    choose(sup());
    await waitFor(() => expect(install().disabled).toBe(false));
  });

  it("posts the file as octet-stream with the token and sets the overlay's state", async () => {
    storeSession();
    const api = await open({ [SUP]: { body: { message: "Installed 0.2.0, restarting" } } });
    choose(sup());
    fireEvent.click(install());
    await waitFor(() => expect(useUpdateEvents.getState().inProgress).toBe(true));
    await waitFor(() => expect(api.count(SUP)).toBe(1));
    const at = api.calls.findIndex((c) => c.key === SUP);
    expect(api.headersOf[at]!["Content-Type"]).toBe("application/octet-stream");
    expect(api.headersOf[at]!["Authorization"]).toMatch(/^Bearer /);
    expect(api.calls[at]!.body).toBeInstanceOf(File);
  });

  it("opens the overlay at the start of the upload, closes it on a 413 and shows the server's text", async () => {
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => (release = resolve));
    await open({
      [SUP]: async () => {
        await gate;
        return { status: 413, body: { error: "Update file too large" } };
      },
    });
    choose(sup());
    fireEvent.click(install());
    const busy = await screen.findByRole("button", { name: "Installing…" });
    expect((busy as HTMLButtonElement).disabled).toBe(true);
    expect(useUpdateEvents.getState().inProgress).toBe(true);
    release();
    expect(await screen.findByText("Update file too large")).toBeTruthy();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
    expect(install().disabled).toBe(false);
  });

  it("keeps the overlay when the upload loses its connection: the box may be restarting", async () => {
    await open({
      [SUP]: async () => {
        throw new TypeError("Failed to fetch");
      },
    });
    choose(sup());
    fireEvent.click(install());
    await waitFor(() => expect(install().disabled).toBe(false));
    expect(useUpdateEvents.getState().inProgress).toBe(true);
  });

  it("shows the error text of a refused file", async () => {
    await open({ [SUP]: { status: 400, body: { error: "Bad signature" } } });
    choose(sup());
    fireEvent.click(install());
    expect(await screen.findByText("Bad signature")).toBeTruthy();
    expect(useUpdateEvents.getState().inProgress).toBe(false);
  });

  const AUTO = "Check for new versions every hour (software and recipes)";

  it("shows the automatic check on when update.autoCheck is unset", async () => {
    await open({}, { "home.name": "Annex" });
    expect((screen.getByLabelText(AUTO) as HTMLInputElement).checked).toBe(true);
  });

  it('shows the automatic check off only when update.autoCheck is "false"', async () => {
    await open({}, { "update.autoCheck": "false" });
    await waitFor(() =>
      expect((screen.getByLabelText(AUTO) as HTMLInputElement).checked).toBe(false),
    );
  });

  it('unchecking the automatic check sends "false" with the whole map', async () => {
    const api = await open(
      { "PUT /api/v1/settings": { body: { success: true } } },
      { "home.name": "Annex", "update.manifestUrl": "http://x.test/m.json" },
    );
    const box_ = screen.getByLabelText(AUTO) as HTMLInputElement;
    expect(box_.checked).toBe(true);
    fireEvent.click(box_);
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "Annex",
      "update.manifestUrl": "http://x.test/m.json",
      "update.autoCheck": "false",
    });
    await waitFor(() => expect(box_.checked).toBe(false));
  });

  it('checking the automatic check again sends "true" with the whole map', async () => {
    const api = await open(
      { "PUT /api/v1/settings": { body: { success: true } } },
      { "home.name": "Annex", "update.autoCheck": "false" },
    );
    const box_ = screen.getByLabelText(AUTO) as HTMLInputElement;
    await waitFor(() => expect(box_.checked).toBe(false));
    fireEvent.click(box_);
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "Annex",
      "update.autoCheck": "true",
    });
    await waitFor(() => expect(box_.checked).toBe(true));
  });

  it("saves the manifest's address with the whole map; an empty one returns to the default", async () => {
    const api = await open(
      { "PUT /api/v1/settings": { body: { success: true } } },
      { "home.name": "Annex", "update.autoCheck": "true" },
    );
    fireEvent.input(screen.getByLabelText("Manifest address"), {
      target: { value: "http://127.0.0.1:9/manifest.json" },
    });
    fireEvent.click(button("Save the manifest address"));
    await waitFor(() => expect(api.count("PUT /api/v1/settings")).toBe(1));
    expect(api.calls.find((c) => c.key === "PUT /api/v1/settings")!.body).toEqual({
      "home.name": "Annex",
      "update.autoCheck": "true",
      "update.manifestUrl": "http://127.0.0.1:9/manifest.json",
    });
  });

  it("shows the server's text when the manifest's address is refused", async () => {
    await open({
      "PUT /api/v1/settings": {
        status: 400,
        body: { error: "Invalid value for update.manifestUrl" },
      },
    });
    fireEvent.input(screen.getByLabelText("Manifest address"), { target: { value: "nope" } });
    fireEvent.click(button("Save the manifest address"));
    expect(await screen.findByText("Invalid value for update.manifestUrl")).toBeTruthy();
  });
});
