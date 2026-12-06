import { act, cleanup, fireEvent, render, screen } from "@testing-library/preact";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Network, Status } from "./api";
import { dictionaries } from "./texts";
import { WifiSetupPage } from "./WifiSetupPage";

/** The box, as the page sees it: mutable, so a test moves it between two polls. */
interface Box {
  status: Status;
  networks: Network[];
  scanning: boolean;
  /** The box answers nothing (the phone left the hotspot). */
  down: boolean;
  /** The status answers never come (a hung connection). */
  hang: boolean;
  posts: { ssid: string; password: string }[];
  networksCalls: string[];
}

const NETWORKS: Network[] = [
  { ssid: "Home-Test", signal: 4, secure: true },
  { ssid: "Cafe-Open", signal: 1, secure: false },
  { ssid: "Neighbour", signal: 1, secure: true },
];

function open(over: Partial<Status> = {}): Status {
  return {
    state: "open",
    error: null,
    name: "solite-ab12cd",
    address: null,
    saved: false,
    closesIn: 420,
    windowLeft: 420,
    ...over,
  };
}

let box: Box;

function reply(body: unknown, status = 200) {
  return new Response(JSON.stringify(body), { status });
}

beforeEach(() => {
  vi.useFakeTimers();
  box = {
    status: open(),
    networks: NETWORKS,
    scanning: false,
    down: false,
    hang: false,
    posts: [],
    networksCalls: [],
  };
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url: string, init?: RequestInit) => {
      if (box.down) throw new TypeError("network down");
      const method = init?.method ?? "GET";
      if (url.includes("/networks")) {
        box.networksCalls.push(url);
        return reply({ networks: box.networks, scanning: box.scanning });
      }
      if (method === "POST") {
        box.posts.push(JSON.parse(String(init?.body)));
        box.status = { ...box.status, state: "joining", error: null };
        return reply(box.status, 202);
      }
      if (box.hang) return new Promise<Response>(() => {});
      return reply(box.status);
    }),
  );
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Lets the page's timers and promises run for `ms` milliseconds. */
async function flush(ms = 0) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function start() {
  render(<WifiSetupPage />);
  await flush(10);
}

async function pick(name: string) {
  fireEvent.click(screen.getByRole("button", { name: new RegExp(name) }));
  await flush();
}

function type(label: string, value: string) {
  fireEvent.input(screen.getByLabelText(label), { target: { value } });
}

async function connect() {
  fireEvent.click(screen.getByRole("button", { name: "Connect" }));
  await flush();
}

describe("WifiSetupPage", () => {
  it("lists the networks the box sends, with locks, its name and the time left", async () => {
    await start();
    const rows = screen
      .getAllByRole("listitem")
      .map((row) => row.textContent)
      .filter(Boolean);
    expect(rows).toEqual(["Home-Test", "Cafe-Open", "Neighbour"]);
    expect(screen.getAllByLabelText("secured")).toHaveLength(2);
    expect(screen.getByText("solite-ab12cd")).toBeTruthy();
    expect(screen.getByText("This hotspot closes in 7 min")).toBeTruthy();
    expect(screen.getByText("Only 2.4 GHz networks are shown")).toBeTruthy();
  });

  it("sends the picked name and the typed password, shows the joining state, disables the form", async () => {
    await start();
    await pick("Home-Test");
    type("Password", "solite-test");
    // Show and hide.
    expect(screen.getByLabelText<HTMLInputElement>("Password").type).toBe("password");
    fireEvent.click(screen.getByRole("button", { name: "Show password" }));
    expect(screen.getByLabelText<HTMLInputElement>("Password").type).toBe("text");
    fireEvent.click(screen.getByRole("button", { name: "Hide password" }));
    expect(screen.getByLabelText<HTMLInputElement>("Password").type).toBe("password");
    await connect();
    expect(box.posts).toEqual([{ ssid: "Home-Test", password: "solite-test" }]);
    expect(screen.getByText("Connecting to Home-Test...")).toBeTruthy();
    expect(screen.queryByLabelText("Password")).toBeNull();
    expect(screen.queryByRole("button", { name: "Connect" })).toBeNull();
  });

  it("an open network asks for no password and sends an empty one", async () => {
    await start();
    await pick("Cafe-Open");
    expect(screen.queryByLabelText("Password")).toBeNull();
    expect(screen.getByText("Open network, no password")).toBeTruthy();
    await connect();
    expect(box.posts).toEqual([{ ssid: "Cafe-Open", password: "" }]);
  });

  it("'Other network' sends the name that was typed", async () => {
    await start();
    fireEvent.click(screen.getByRole("button", { name: "Other network" }));
    await flush();
    type("Network name", "Hidden-Net");
    type("Password", "another-pass");
    await connect();
    expect(box.posts).toEqual([{ ssid: "Hidden-Net", password: "another-pass" }]);
  });

  it("will not send a password the box would refuse", async () => {
    await start();
    await pick("Home-Test");
    type("Password", "short");
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Connect" }).disabled).toBe(true);
    type("Password", "long-enough-1");
    expect(screen.getByRole<HTMLButtonElement>("button", { name: "Connect" }).disabled).toBe(false);
  });

  it.each([
    ["wrongPassword", "Wrong password"],
    ["notFound", "Network not found: is it in range and on 2.4 GHz?"],
    ["noAddress", "No address from the network"],
    ["failed", "Could not connect"],
  ] as const)(
    "a failure %s is said in words, with the form and the network kept",
    async (error, words) => {
      await start();
      await pick("Home-Test");
      type("Password", "solite-test");
      await connect();
      box.status = open({ state: "failed", error });
      await flush(2000);
      expect(screen.getByText(words)).toBeTruthy();
      expect(screen.getByText("Home-Test")).toBeTruthy();
      expect(screen.getByRole("button", { name: "Connect" })).toBeTruthy();
      // The password typed is still there for a second try.
      expect(screen.getByLabelText<HTMLInputElement>("Password").value).toBe("solite-test");
    },
  );

  it("joined: the address, the link, the account sentence; a failed save is said", async () => {
    box.status = open({ state: "joined", address: "192.168.1.42", saved: true, windowLeft: 480 });
    await start();
    expect(
      screen.getByText("Connected. Your Solite is at http://192.168.1.42/ (name solite-ab12cd)"),
    ).toBeTruthy();
    expect(screen.getByRole<HTMLAnchorElement>("link", { name: "Open Solite" }).href).toBe(
      "http://192.168.1.42/",
    );
    expect(
      screen.getByText(
        "Rejoin your home Wi-Fi on this phone, then open the link. Create your account within 8 min of plugging Solite in",
      ),
    ).toBeTruthy();
    expect(screen.queryByText(/could not keep the settings/)).toBeNull();
    cleanup();
    box.status = open({ state: "joined", address: "192.168.1.42", saved: false, windowLeft: 480 });
    await start();
    expect(screen.getByText(/could not keep the settings/)).toBeTruthy();
  });

  it("joined with 300 s or 0 s left of the window", async () => {
    box.status = open({ state: "joined", address: "192.168.1.42", saved: true, windowLeft: 300 });
    await start();
    expect(screen.getByText(/within 5 min of plugging Solite in/)).toBeTruthy();
    cleanup();
    box.status = open({ state: "joined", address: "192.168.1.42", saved: true, windowLeft: 0 });
    await start();
    expect(
      screen.getByText(/If Solite asks you to unplug it, do so and open the link again/),
    ).toBeTruthy();
  });

  it("a joined screen stays when the box stops answering afterwards", async () => {
    box.status = open({ state: "joined", address: "192.168.1.42", saved: true, windowLeft: 480 });
    await start();
    box.down = true;
    await flush(130_000);
    expect(screen.getByRole("link", { name: "Open Solite" })).toBeTruthy();
    expect(screen.queryByText(/The hotspot is closed/)).toBeNull();
  });

  it("polls that fail for under 120 s after a join started say 'Reconnecting', not a failure", async () => {
    await start();
    await pick("Home-Test");
    type("Password", "solite-test");
    await connect();
    box.down = true;
    await flush(30_000);
    expect(screen.getByText("Reconnecting to Solite-ab12cd...")).toBeTruthy();
    expect(screen.queryByText("Could not connect")).toBeNull();
    expect(screen.queryByText("Wrong password")).toBeNull();
    // The box answers again, joined.
    box.down = false;
    box.status = open({ state: "joined", address: "192.168.1.42", saved: true, windowLeft: 400 });
    await flush(2000);
    expect(screen.getByRole("link", { name: "Open Solite" })).toBeTruthy();
  });

  it("polls that fail for 120 s give the closed state with the name and its address", async () => {
    await start();
    box.down = true;
    await flush(125_000);
    expect(screen.getByText(/The hotspot is closed/)).toBeTruthy();
    expect(screen.getByText(/solite-ab12cd/).textContent).toContain("http://solite-ab12cd.lan/");
  });

  it("a countdown that reaches 0 gives the closed state", async () => {
    box.status = open({ closesIn: 3 });
    await start();
    expect(screen.queryByText(/The hotspot is closed/)).toBeNull();
    // The box closes: its answers stop and the page's own countdown runs out.
    box.hang = true;
    await flush(4000);
    expect(screen.getByText(/The hotspot is closed/)).toBeTruthy();
  });

  it("the closed state polls every 10 s and returns to the form when the box answers", async () => {
    await start();
    box.down = true;
    await flush(125_000);
    expect(screen.getByText(/The hotspot is closed/)).toBeTruthy();
    const calls = vi.mocked(fetch).mock.calls.length;
    await flush(30_000);
    // Three polls in 30 s, not fifteen.
    const polled = vi.mocked(fetch).mock.calls.length - calls;
    expect(polled).toBeGreaterThanOrEqual(2);
    expect(polled).toBeLessThanOrEqual(4);
    box.down = false;
    await flush(10_000);
    expect(screen.queryByText(/The hotspot is closed/)).toBeNull();
    expect(screen.getByText("Wi-Fi networks")).toBeTruthy();
  });

  it("the time left goes down between two polls", async () => {
    box.status = open({ closesIn: 420 });
    await start();
    expect(screen.getByText("This hotspot closes in 7 min")).toBeTruthy();
    // No more answers: the page counts on its own.
    box.hang = true;
    await flush(1000);
    expect(screen.getByText("This hotspot closes in 7 min")).toBeTruthy();
    await flush(61_000);
    expect(screen.getByText("This hotspot closes in 6 min")).toBeTruthy();
    await flush(300_000);
    expect(screen.getByText(/closes in \d+ s|closes in \d min/)).toBeTruthy();
  });

  it("Refresh is disabled while a scan runs and a new list follows", async () => {
    box.scanning = true;
    await start();
    const button = screen.getByRole<HTMLButtonElement>("button", { name: "Scanning..." });
    expect(button.disabled).toBe(true);
    box.scanning = false;
    box.networks = [{ ssid: "Brand-New", signal: 3, secure: true }];
    await flush(3000);
    const ready = screen.getByRole<HTMLButtonElement>("button", { name: "Refresh" });
    expect(ready.disabled).toBe(false);
    expect(screen.getByText("Brand-New")).toBeTruthy();
    fireEvent.click(ready);
    await flush(10);
    expect(box.networksCalls.some((url) => url.includes("refresh=true"))).toBe(true);
    expect(screen.getByText("Your phone may disconnect for a moment")).toBeTruthy();
  });

  it.each([
    ["fr-FR", "Connectez votre Solite au Wi-Fi"],
    ["en-US", "Connect your Solite to Wi-Fi"],
    ["de-DE", "Connect your Solite to Wi-Fi"],
  ])("the browser's language %s picks its words", async (language, title) => {
    vi.spyOn(navigator, "language", "get").mockReturnValue(language);
    await start();
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(title);
  });
});

describe("texts", () => {
  it("has the same keys in both languages and no middle dot or em dash in either", () => {
    expect(Object.keys(dictionaries.fr).sort()).toEqual(Object.keys(dictionaries.en).sort());
    for (const dictionary of Object.values(dictionaries)) {
      for (const sentence of Object.values(dictionary)) {
        expect(sentence).not.toMatch(/[·—•]/);
      }
    }
  });
});
