import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/preact";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { mockApi, resetStores } from "../../test-utils";
import { SowelCard } from "./SowelCard";

const LINK = "GET /api/v1/system/sowel";
const CODE = "POST /api/v1/system/sowel/pairing-code";
const DETACH = "DELETE /api/v1/system/sowel";

const FREE = {
  attached: false,
  name: null,
  url: null,
  attachedAt: null,
  boxAddress: "http://192.168.1.20",
  boxName: "solite-a1b2c3.local",
  connected: false,
};
const ATTACHED = {
  attached: true,
  name: "Maison",
  url: "http://sowel.local:3000",
  attachedAt: "2026-11-29T10:00:00.000Z",
  boxAddress: "http://192.168.1.20",
  boxName: "solite-a1b2c3.local",
  connected: true,
};

afterEach(() => {
  vi.useRealTimers();
  cleanup();
  resetStores();
  setLanguage("en");
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const FAKE: Parameters<typeof vi.useFakeTimers>[0] = {
  toFake: ["setInterval", "clearInterval", "setTimeout", "clearTimeout", "Date"],
};

const tick = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });

/** A card with a code asked, under fake timers; `left` seconds on the code. */
async function withCode(
  link: object = FREE,
  left = 300,
  code = "042517",
  attach = "Attach to Sowel",
) {
  vi.useFakeTimers(FAKE);
  const expiresAt = new Date(Date.now() + left * 1000).toISOString();
  const api = mockApi({
    [LINK]: { body: link },
    [CODE]: { status: 201, body: { code, expiresAt } },
  });
  render(<SowelCard />);
  await tick(0);
  fireEvent.click(screen.getByRole("button", { name: attach }));
  await tick(0);
  return api;
}

const barWidth = () => screen.getByTestId("sowel-code-bar") as HTMLElement;

describe("SowelCard, not attached", () => {
  it("no code: the pill, the one sentence and the attach button", async () => {
    mockApi({ [LINK]: { body: FREE } });
    render(<SowelCard />);
    expect(await screen.findByText("Not attached")).toBeTruthy();
    expect(
      screen.getByText(
        "Once attached, Sowel shows and operates Solite's equipments. They are still set here.",
      ),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    expect(screen.queryByText("Solite's address")).toBeNull();
  });

  it("a code: the box's address, its name, the digits and the waiting pill", async () => {
    const api = await withCode();
    expect(api.count(CODE)).toBe(1);
    expect(screen.getByText("Waiting for Sowel")).toBeTruthy();
    expect(
      screen.getByText('Type these two values in Sowel, page "Link with Solite".'),
    ).toBeTruthy();
    expect(screen.getByLabelText("Solite's address").textContent).toBe("http://192.168.1.20");
    expect(screen.getByText("Or by its name: solite-a1b2c3.local")).toBeTruthy();
    expect(screen.getByLabelText("Pairing code").textContent).toBe("042517");
    expect(screen.getByText("Expires in 5:00")).toBeTruthy();
  });

  it("a code, boxAddress null: the page's own address, no name line when boxName is null", async () => {
    vi.stubGlobal("location", { ...window.location, origin: "http://localhost:8080" });
    await withCode({ ...FREE, boxAddress: null, boxName: null });
    expect(screen.getByLabelText("Solite's address").textContent).toBe("http://localhost:8080");
    expect(screen.queryByText(/Or by its name/)).toBeNull();
  });

  it("the bar follows the time left and turns to the warning colour under 60 s", async () => {
    await withCode(FREE, 213);
    expect(Number.parseFloat(barWidth().style.width)).toBeCloseTo(71, 0);
    expect(screen.getByText("Expires in 3:33")).toBeTruthy();
    expect(barWidth().className).toContain("bg-primary");
    await tick(168_000);
    expect(screen.getByText("Expires in 0:45")).toBeTruthy();
    expect(Number.parseFloat(barWidth().style.width)).toBeCloseTo(15, 0);
    expect(barWidth().className).toContain("bg-warning");
    expect(barWidth().className).not.toContain("bg-primary");
  });

  it("the code that ended unused: the message and the primary New code button", async () => {
    const api = await withCode(FREE, 5);
    expect(api.count(LINK)).toBeGreaterThan(0);
    await tick(6000);
    expect(
      screen.getByText(
        "The code ended before Sowel used it. Ask for a new one: it is valid for 5 minutes.",
      ),
    ).toBeTruthy();
    expect(screen.queryByLabelText("Pairing code")).toBeNull();
    expect(screen.getByRole("button", { name: "New code" })).toBeTruthy();
    expect(screen.getByText("Not attached")).toBeTruthy();
  });

  it("Copy writes the value to the clipboard and reads Copied for 1.5 s", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    await withCode();
    const copies = screen.getAllByRole("button", { name: "Copy" });
    expect(copies).toHaveLength(2);
    fireEvent.click(copies[0]!);
    await tick(0);
    expect(writeText).toHaveBeenCalledWith("http://192.168.1.20");
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
    await tick(1600);
    expect(screen.queryByRole("button", { name: "Copied" })).toBeNull();
    fireEvent.click(screen.getAllByRole("button", { name: "Copy" })[1]!);
    await tick(0);
    expect(writeText).toHaveBeenLastCalledWith("042517");
  });

  it("turns into the attached card when Sowel uses the code", async () => {
    vi.useFakeTimers(FAKE);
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
    expect(screen.getByText("Attached")).toBeTruthy();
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

  it("the card in French says the texts of the spec", async () => {
    setLanguage("fr");
    await withCode(FREE, 300, "042517", "Rattacher à Sowel");
    expect(screen.getByText("En attente de Sowel")).toBeTruthy();
    expect(
      screen.getByText("Saisissez ces deux valeurs dans Sowel, page « Lien avec Solite »."),
    ).toBeTruthy();
    expect(screen.getByLabelText("Adresse du Solite")).toBeTruthy();
    expect(screen.getByText("Ou par son nom : solite-a1b2c3.local")).toBeTruthy();
    expect(screen.getByLabelText("Code d'appairage")).toBeTruthy();
    expect(screen.getByText("Expire dans 5:00")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Copier" })).toHaveLength(2);
  });
});

describe("SowelCard, attached", () => {
  it("connected: the success pill; not connected: the warning pill", async () => {
    mockApi({ [LINK]: [{ body: ATTACHED }, { body: { ...ATTACHED, connected: false } }] });
    const { useSowel } = await import("../../store/useSowel");
    render(<SowelCard />);
    const connected = await screen.findByText("Connected");
    expect(connected.className).toContain("text-success");
    expect(screen.getByText("Maison")).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    const not = screen.getByText("Not connected");
    expect(not.className).toContain("text-warning-ink");
    expect(screen.queryByText("Connected")).toBeNull();
  });

  it("the Sowel's address is a link in a new tab, and the line is left out without one", async () => {
    mockApi({ [LINK]: [{ body: ATTACHED }, { body: { ...ATTACHED, url: null } }] });
    const { useSowel } = await import("../../store/useSowel");
    render(<SowelCard />);
    const anchor = (await screen.findByText("http://sowel.local:3000")) as HTMLAnchorElement;
    expect(anchor.getAttribute("href")).toBe("http://sowel.local:3000");
    expect(anchor.getAttribute("target")).toBe("_blank");
    expect(screen.getByText("Address")).toBeTruthy();
    expect(screen.getByText("Since")).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    expect(screen.queryByText("Address")).toBeNull();
  });

  it("reads the state every 10 s while visible, never while hidden, at once when shown again", async () => {
    vi.useFakeTimers(FAKE);
    const api = mockApi({ [LINK]: { body: ATTACHED } });
    render(<SowelCard />);
    await tick(0);
    const reads = () => api.count(LINK);
    const first = reads();
    await tick(10_100);
    expect(reads()).toBe(first + 1);
    const hidden = vi.spyOn(document, "hidden", "get").mockReturnValue(true);
    await tick(30_000);
    expect(reads()).toBe(first + 1);
    hidden.mockReturnValue(false);
    await act(async () => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await tick(0);
    expect(reads()).toBe(first + 2);
  });

  it("the card in English and French says the attached texts", async () => {
    mockApi({ [LINK]: { body: ATTACHED } });
    render(<SowelCard />);
    expect(
      await screen.findByText(
        "Sowel shows and operates Solite's equipments. They are still set here.",
      ),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "Detach from Sowel" })).toBeTruthy();
    cleanup();
    setLanguage("fr");
    render(<SowelCard />);
    expect(await screen.findByText("Rattaché")).toBeTruthy();
    expect(screen.getByText("Connexion")).toBeTruthy();
    expect(screen.getByText("Connecté")).toBeTruthy();
    expect(screen.getByText("Depuis le")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Détacher de Sowel" })).toBeTruthy();
  });

  it("detaches after a one-sentence confirmation, and Cancel sends nothing", async () => {
    const api = mockApi({ [LINK]: { body: ATTACHED }, [DETACH]: { status: 204 } });
    render(<SowelCard />);
    fireEvent.click(await screen.findByRole("button", { name: "Detach from Sowel" }));
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByText("Sowel will no longer have access to Solite.")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(api.count(DETACH)).toBe(0);
    fireEvent.click(screen.getByRole("button", { name: "Detach from Sowel" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Detach" }));
    expect(await screen.findByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    expect(api.count(DETACH)).toBe(1);
  });

  it("follows an attach and a detach seen by the store (system.sowel.changed)", async () => {
    mockApi({ [LINK]: [{ body: FREE }, { body: ATTACHED }, { body: FREE }] });
    const { useSowel } = await import("../../store/useSowel");
    render(<SowelCard />);
    expect(await screen.findByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    expect(screen.getByText("Attached")).toBeTruthy();
    await act(async () => {
      await useSowel.getState().fetch();
    });
    expect(screen.getByRole("button", { name: "Attach to Sowel" })).toBeTruthy();
  });
});
