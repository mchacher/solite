// The setup hotspot's page (spec 101, R5): the networks the box hears, a password, the join and
// its outcome. It polls the box every 2 s; a poll that fails is never shown as a failure of the
// join (the phone leaves the hotspot's channel while the box joins).
import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { Eye, EyeOff, Loader2, Lock, RefreshCw } from "lucide-react";
import { SoliteLogo } from "../components/layout/SoliteLogo";
import {
  WifiApiError,
  getNetworks,
  getStatus,
  join,
  type JoinError,
  type Network,
  type Status,
} from "./api";
import { pickLanguage, text, type Language, type TextKey } from "./texts";

/** The page polls the box this often, in ms; every 10 s once it believes the hotspot is closed. */
const POLL_MS = 2000;
const POLL_CLOSED_MS = 10_000;
/** Without an answer for this long the hotspot is taken as closed, in ms. */
const SILENCE_MS = 120_000;

const INPUT =
  "w-full px-3 py-2 text-body bg-background border border-border rounded-sm text-text placeholder:text-text-tertiary focus:outline-none focus:border-primary";
const BUTTON =
  "w-full flex items-center justify-center gap-2 px-4 py-2.5 bg-primary-fill text-white text-body font-medium rounded-sm hover:bg-primary-fill-hover transition-colors duration-150 disabled:opacity-50";

/** The checks of the box for a password: empty, 8 to 63 printable ASCII, or 64 hex digits. */
function passwordValid(password: string): boolean {
  if (password.length === 0) return true;
  if (password.length === 64) return /^[0-9a-fA-F]{64}$/.test(password);
  return password.length >= 8 && password.length <= 63 && /^[ -~]+$/.test(password);
}

/** What was picked: a listed network, or the free text of "Other network". */
interface Choice {
  ssid: string;
  secure: boolean;
  other: boolean;
}

function Bars({ level }: { level: number }) {
  return (
    <span className="inline-flex items-end gap-0.5 h-4" aria-hidden="true">
      {[1, 2, 3, 4].map((bar) => (
        <span
          key={bar}
          className={`w-1 rounded-sm ${bar <= level ? "bg-primary" : "bg-border"}`}
          style={{ height: `${bar * 25}%` }}
        />
      ))}
    </span>
  );
}

export function WifiSetupPage() {
  const language: Language = pickLanguage(navigator.language);
  const tr = (key: TextKey, values?: Record<string, string | number>) =>
    text(language, key, values);

  const [status, setStatus] = useState<Status | null>(null);
  const [networks, setNetworks] = useState<Network[]>([]);
  const [scanning, setScanning] = useState(false);
  const [choice, setChoice] = useState<Choice | null>(null);
  const [otherName, setOtherName] = useState("");
  const [password, setPassword] = useState("");
  const [shown, setShown] = useState(false);
  const [formError, setFormError] = useState<TextKey | null>(null);
  /** Polls are failing and this long has gone since the last answer, in ms (0 when they work). */
  const [silentFor, setSilentFor] = useState(0);
  /** The status that said `joined`: kept, whatever the polls do afterwards. */
  const [joined, setJoined] = useState<Status | null>(null);
  const [now, setNow] = useState(Date.now());
  const answeredAt = useRef(Date.now());
  const received = useRef({ closesIn: 0, at: Date.now() });

  // Polls the status; its delay is 2 s, 10 s once the hotspot is taken as closed.
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const poll = async () => {
      let delay = POLL_MS;
      try {
        const next = await getStatus();
        if (stopped) return;
        answeredAt.current = Date.now();
        received.current = { closesIn: next.closesIn, at: Date.now() };
        setSilentFor(0);
        setStatus(next);
        if (next.state === "joined") setJoined(next);
      } catch {
        if (stopped) return;
        const silent = Date.now() - answeredAt.current;
        setSilentFor(silent);
        if (silent >= SILENCE_MS) delay = POLL_CLOSED_MS;
      }
      if (!stopped) timer = setTimeout(poll, delay);
    };
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);

  // The list, on load.
  useEffect(() => {
    let stopped = false;
    const load = async (attempt: number) => {
      try {
        const list = await getNetworks(false);
        if (stopped) return;
        setNetworks(list.networks);
        setScanning(list.scanning);
        // The first scan may still run when the page loads: look again shortly.
        if (list.scanning && attempt < 8) setTimeout(() => void load(attempt + 1), 1500);
      } catch {
        if (!stopped && attempt < 4) setTimeout(() => void load(attempt + 1), 3000);
      }
    };
    void load(0);
    return () => {
      stopped = true;
    };
  }, []);

  // The countdown goes down between polls.
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);

  const refresh = async () => {
    setScanning(true);
    try {
      const list = await getNetworks(true);
      setNetworks(list.networks);
      setScanning(list.scanning);
      // Look again until the scan is done.
      for (let i = 0; i < 8 && list.scanning; i += 1) {
        await new Promise((resolve) => setTimeout(resolve, 1500));
        const again = await getNetworks(false);
        setNetworks(again.networks);
        setScanning(again.scanning);
        if (!again.scanning) break;
      }
    } catch {
      setScanning(false);
    }
  };

  const name = status?.name ?? joined?.name ?? "solite";
  const hotspot = `Solite-${name.replace(/^solite-/i, "")}`;
  const remaining = status
    ? Math.max(0, received.current.closesIn - Math.floor((now - received.current.at) / 1000))
    : null;
  const clock = (seconds: number) =>
    seconds >= 60 ? tr("minutes", { n: Math.ceil(seconds / 60) }) : tr("seconds", { n: seconds });

  // Closed: the box has been silent too long, or its countdown ended with no join running.
  const silent = silentFor >= SILENCE_MS;
  const ended =
    status !== null && status.state !== "joining" && status.state !== "joined" && remaining === 0;
  const closed = joined === null && (silent || ended);
  const joining = status?.state === "joining";
  const reconnecting = joined === null && silentFor > 0 && !silent;

  const picked = choice?.other ? otherName.trim() : (choice?.ssid ?? "");
  const needsPassword = choice !== null && (choice.secure || choice.other);
  const canConnect =
    picked.length > 0 &&
    (!choice?.secure || password.length > 0) &&
    passwordValid(needsPassword ? password : "");

  const connect = async (event: Event) => {
    event.preventDefault();
    if (!choice || !canConnect) return;
    setFormError(null);
    try {
      const next = await join(picked, needsPassword ? password : "");
      answeredAt.current = Date.now();
      received.current = { closesIn: next.closesIn, at: Date.now() };
      setStatus(next);
    } catch (error) {
      if (error instanceof WifiApiError && error.status === 400) setFormError("invalidPassword");
      else if (error instanceof WifiApiError && error.status === 409) {
        // A join is running or done: the next poll says which.
      } else setFormError("failed");
    }
  };

  const passwordProps = {
    id: "wifi-password",
    className: INPUT,
    value: password,
    onInput: (e: { currentTarget: HTMLInputElement }) => setPassword(e.currentTarget.value),
    autoComplete: "off",
    autoCapitalize: "off" as const,
  };

  const frame = (children: ComponentChildren) => (
    <div className="flex items-center justify-center min-h-dvh bg-background">
      <div className="w-full max-w-sm mx-4 py-6">
        <div className="text-center mb-6">
          <SoliteLogo size={72} showWordmark className="inline-block mb-2" />
          <h1 className="text-title text-text mt-2">{tr("title")}</h1>
        </div>
        {children}
      </div>
    </div>
  );

  if (joined) {
    const url = `http://${joined.address ?? ""}/`;
    const minutes = Math.ceil(joined.windowLeft / 60);
    return frame(
      <div className="card p-6 space-y-4">
        <p className="text-body text-text">{tr("joined", { url, name: joined.name })}</p>
        {!joined.saved && <p className="text-small text-warning">{tr("notSaved")}</p>}
        <a href={url} className={BUTTON}>
          {tr("openSolite")}
        </a>
        <p className="text-small text-text-secondary">
          {joined.windowLeft > 0 ? tr("next", { min: minutes }) : tr("unplug")}
        </p>
      </div>,
    );
  }

  if (closed) {
    return frame(
      <div className="card p-6">
        <p className="text-body text-text">{tr("closed", { name, url: `http://${name}.lan/` })}</p>
      </div>,
    );
  }

  if (joining) {
    return frame(
      <div className="card p-6">
        <p className="flex items-center gap-2 text-body text-text">
          <Loader2 size={16} className="animate-spin" />
          {tr("joining", { ssid: picked || "..." })}
        </p>
        {reconnecting && (
          <p className="text-small text-text-secondary mt-3">{tr("reconnecting", { hotspot })}</p>
        )}
      </div>,
    );
  }

  const errorText: TextKey | null = status?.error ? (status.error as JoinError) : null;
  return frame(
    <div className="card p-6 space-y-4">
      <div className="text-small text-text-secondary space-y-1">
        <p>
          {tr("boxName")}: <span className="text-text">{name}</span>
        </p>
        <p>{tr("only24")}</p>
        {remaining !== null && <p>{tr("closesIn", { time: clock(remaining) })}</p>}
      </div>
      {reconnecting && (
        <p className="text-small text-text-secondary">{tr("reconnecting", { hotspot })}</p>
      )}

      {choice === null ? (
        <div>
          <div className="flex items-center justify-between mb-2">
            <h2 className="text-small font-medium text-text-secondary">{tr("networks")}</h2>
            <button
              type="button"
              onClick={() => void refresh()}
              disabled={scanning}
              className="flex items-center gap-1 text-small text-primary disabled:opacity-50"
            >
              <RefreshCw size={14} className={scanning ? "animate-spin" : ""} />
              {scanning ? tr("scanning") : tr("refresh")}
            </button>
          </div>
          <p className="text-caption text-text-tertiary mb-2">{tr("refreshHint")}</p>
          {networks.length === 0 && (
            <p className="text-small text-text-secondary mb-2">{tr("none")}</p>
          )}
          <ul className="divide-y divide-border">
            {networks.map((network) => (
              <li key={network.ssid}>
                <button
                  type="button"
                  className="w-full flex items-center justify-between py-2.5 text-left text-body text-text"
                  onClick={() => {
                    setChoice({ ssid: network.ssid, secure: network.secure, other: false });
                    setPassword("");
                    setFormError(null);
                  }}
                >
                  <span className="truncate">{network.ssid}</span>
                  <span className="flex items-center gap-2 text-text-secondary">
                    {network.secure && <Lock size={14} aria-label="secured" />}
                    <Bars level={network.signal} />
                  </span>
                </button>
              </li>
            ))}
          </ul>
          <button
            type="button"
            className="w-full py-2.5 text-left text-body text-primary"
            onClick={() => {
              setChoice({ ssid: "", secure: false, other: true });
              setPassword("");
              setFormError(null);
            }}
          >
            {tr("other")}
          </button>
        </div>
      ) : (
        <form onSubmit={connect} className="space-y-4">
          {choice.other ? (
            <div>
              <label
                htmlFor="wifi-name"
                className="block text-small font-medium text-text-secondary mb-1"
              >
                {tr("otherName")}
              </label>
              <input
                id="wifi-name"
                type="text"
                className={INPUT}
                value={otherName}
                maxLength={32}
                onInput={(e) => setOtherName(e.currentTarget.value)}
                autoComplete="off"
                autoCapitalize="off"
              />
            </div>
          ) : (
            <p className="text-body font-medium text-text">{choice.ssid}</p>
          )}
          {needsPassword ? (
            <div>
              <label
                htmlFor="wifi-password"
                className="block text-small font-medium text-text-secondary mb-1"
              >
                {tr("password")}
              </label>
              <div className="flex gap-2">
                {shown ? (
                  <input type="text" {...passwordProps} />
                ) : (
                  <input type="password" {...passwordProps} />
                )}
                <button
                  type="button"
                  className="px-3 text-text-secondary"
                  aria-label={shown ? tr("hide") : tr("show")}
                  onClick={() => setShown(!shown)}
                >
                  {shown ? <EyeOff size={16} /> : <Eye size={16} />}
                </button>
              </div>
            </div>
          ) : (
            <p className="text-small text-text-secondary">{tr("openNetwork")}</p>
          )}
          <p className="text-caption text-text-tertiary">{tr("warning")}</p>
          {(errorText || formError) && (
            <p className="text-small text-error">{tr(formError ?? errorText ?? "failed")}</p>
          )}
          <button type="submit" disabled={!canConnect} className={BUTTON}>
            {tr("connect")}
          </button>
          <button
            type="button"
            className="w-full text-small text-primary"
            onClick={() => setChoice(null)}
          >
            {tr("change")}
          </button>
        </form>
      )}
    </div>,
  );
}
