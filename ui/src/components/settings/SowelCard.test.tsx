import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { mockApi, resetStores } from "../../test-utils";
import { SowelCard } from "./SowelCard";

const LINK = "GET /api/v1/system/sowel";
const CODE = "POST /api/v1/system/sowel/pairing-code";
const DETACH = "DELETE /api/v1/system/sowel";

const FREE = { attached: false, name: null, url: null, attachedAt: null };
const ATTACHED = {
  attached: true,
  name: "Sowel",
  url: "http://sowel.local:3000",
  attachedAt: "2026-11-29T10:00:00.000Z",
};

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const tick = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });

describe("SowelCard", () => {
  it("asks for a code, shows it with its time left, and says when it ended", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "Date"] });
    const expiresAt = new Date(Date.now() + 300_000).toISOString();
    const api = mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 201, body: { code: "042517", expiresAt } },
    });
    render(<SowelCard />);
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: "Attach to Sowel" }));
    await tick(0);
    expect(api.count(CODE)).toBe(1);
    expect(screen.getByLabelText("Pairing code").textContent).toBe("042517");
    expect(screen.getByText("Valid for 5:00. Type it in Sowel.")).toBeTruthy();
    await tick(61_000);
    expect(screen.getByText("Valid for 3:59. Type it in Sowel.")).toBeTruthy();
    // The box is asked meanwhile whether Sowel has used the code.
    expect(api.count(LINK)).toBeGreaterThan(2);
    await tick(240_000);
    expect(screen.getByText("The code has ended. Ask for a new one.")).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
    expect(screen.getByRole("button", { name: "New code" })).toBeTruthy();
  });

  it("turns into the attached card when Sowel uses the code", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "Date"] });
    const expiresAt = new Date(Date.now() + 300_000).toISOString();
    mockApi({
      [LINK]: [{ body: FREE }, { body: ATTACHED }],
      [CODE]: { status: 201, body: { code: "111111", expiresAt } },
    });
    render(<SowelCard />);
    await tick(0);
    fireEvent.click(screen.getByRole("button", { name: "Attach to Sowel" }));
    await tick(0);
    await tick(3100);
    expect(screen.getByText("Attached to Sowel")).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
  });

  it("shows the text of a refusal", async () => {
    mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 409, body: { error: "Already attached to Sowel" } },
    });
    render(<SowelCard />);
    fireEvent.click(await screen.findByRole("button", { name: "Attach to Sowel" }));
    expect(await screen.findByText("Already attached to Sowel")).toBeTruthy();
  });

  it("detaches after a confirmation, and Cancel sends nothing", async () => {
    const api = mockApi({ [LINK]: { body: ATTACHED }, [DETACH]: { status: 204 } });
    render(<SowelCard />);
    expect(await screen.findByText("Attached to Sowel")).toBeTruthy();
    expect(screen.getByText("http://sowel.local:3000")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Detach" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
    expect(api.count(DETACH)).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Detach" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Detach" }));
    expect(await screen.findByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    expect(api.count(DETACH)).toBe(1);
  });

  it("shows the new text and the page's address with the code, never before a code", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "setTimeout", "Date"] });
    vi.stubGlobal("location", { ...window.location, origin: "http://192.168.1.20" });
    const expiresAt = new Date(Date.now() + 300_000).toISOString();
    mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 201, body: { code: "042517", expiresAt } },
    });
    render(<SowelCard />);
    await tick(0);
    expect(
      screen.getByText(
        "Sowel shows and operates this box's equipments. They are set here. Ask for a code, then type the code and this address in your Sowel.",
      ),
    ).toBeTruthy();
    expect(screen.queryByText("Address to type in Sowel")).toBeNull();
    expect(screen.queryByText("http://192.168.1.20")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Attach to Sowel" }));
    await tick(0);
    expect(screen.getByText("Address to type in Sowel")).toBeTruthy();
    expect(screen.getByText("http://192.168.1.20")).toBeTruthy();
  });

  it("attached: the first sentences, the Sowel's address as recorded, the new confirmation", async () => {
    mockApi({ [LINK]: { body: ATTACHED }, [DETACH]: { status: 204 } });
    render(<SowelCard />);
    expect(await screen.findByText("Attached to Sowel")).toBeTruthy();
    expect(
      screen.getByText("Sowel shows and operates this box's equipments. They are set here."),
    ).toBeTruthy();
    expect(screen.getByText("http://sowel.local:3000")).toBeTruthy();
    expect(screen.queryByText("Address to type in Sowel")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Detach" }));
    expect(
      within(screen.getByRole("dialog")).getByText(
        "Sowel's access is revoked. Sowel must be attached again with a new code.",
      ),
    ).toBeTruthy();
  });

  it("follows an attach and a detach seen by the store (system.sowel.changed)", async () => {
    mockApi({ [LINK]: [{ body: FREE }, { body: ATTACHED }, { body: FREE }] });
    const { useSowel } = await import("../../store/useSowel");
    render(<SowelCard />);
    expect(await screen.findByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    expect(screen.getByText("Attached to Sowel")).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    expect(screen.getByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
  });

  it("a standard account whose code request is refused sees the error text and no code", async () => {
    mockApi({
      [LINK]: { body: FREE },
      [CODE]: { status: 403, body: { error: "Admin access required" } },
    });
    render(<SowelCard />);
    fireEvent.click(await screen.findByRole("button", { name: "Attach to Sowel" }));
    expect(await screen.findByText("Admin access required")).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
  });
});
