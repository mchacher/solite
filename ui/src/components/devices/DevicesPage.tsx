// Ported from Sowel ui/src/pages/DevicesPage.tsx (Sowel commit 5da84dc1, UI 1.87.0), cut (spec 019,
// R3): the title and subtitle, the integration tabs (only when the devices come from more than one
// integration, as Sowel), `DeviceList` of every device sorted by name, Sowel's empty and error
// states; no search, no sort, no source filter. Spec 115: pairing happens here, not on a screen of
// its own: "Allow pairing" and its strip, the devices found first, marked "New", with "Set up".
import { useEffect, useState } from "react";
import { Radio } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useAuth } from "../../store/useAuth";
import { useDevices } from "../../store/useDevices";
import { usePairing } from "../../store/usePairing";
import { PageHeader, PageHeaderButton } from "../layout/PageHeader";
import { TabButton } from "../ui/TabButton";
import { INTEGRATIONS } from "../discovery/integrations";
import { DeviceList } from "./DeviceList";
import { PairingStrip } from "./PairingStrip";
import { SetupModal } from "./SetupModal";

const ALL_TAB = "all";

export function DevicesPage() {
  const { t } = useTranslation();
  const devices = useDevices((s) => s.devices);
  const loadError = useDevices((s) => s.error);
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const pairingOpen = usePairing((s) => s.open);
  const pairingError = usePairing((s) => s.error);
  const newIds = usePairing((s) => s.newIds);
  const [tab, setTab] = useState(ALL_TAB);
  const [setup, setSetup] = useState<string | null>(null);
  // The "New" marks cover the time the page is open, and last until it is left. An
  // administrator's page reads the pairing window: it may have been opened from another tab.
  useEffect(() => {
    usePairing.getState().setPageOpen(true);
    void usePairing.getState().refresh();
    return () => usePairing.getState().setPageOpen(false);
  }, []);

  const all = Object.values(devices);
  // The marks of the devices still there, the latest first; a device removed meanwhile is gone.
  const marked = [...newIds].reverse().filter((id) => devices[id]);
  // A device removed while its Setup dialog was open: forget it, so a new pairing of the same
  // device does not reopen the dialog by itself.
  useEffect(() => {
    if (setup && !marked.includes(setup)) setSetup(null);
  }, [setup, marked]);
  const rank = new Map(marked.map((id, i) => [id, i]));
  const tabs = Array.from(new Set(all.map((d) => d.integrationId).filter(Boolean))).sort((a, b) =>
    a.localeCompare(b),
  );
  // A tab that no longer exists falls back to all of them.
  const shown = tab === ALL_TAB || tabs.includes(tab) ? tab : ALL_TAB;
  // The devices found come first, the latest first; the others keep their order by name.
  const list = (shown === ALL_TAB ? all : all.filter((d) => d.integrationId === shown)).sort(
    (a, b) => {
      const ra = rank.get(a.id);
      const rb = rank.get(b.id);
      if (ra !== undefined || rb !== undefined) return (ra ?? Infinity) - (rb ?? Infinity);
      return a.name.localeCompare(b.name);
    },
  );
  const online = all.filter((d) => d.status === "online").length;
  const labelOf = (id: string) => {
    const known = INTEGRATIONS.find((i) => i.id === id);
    return known ? t(known.labelKey) : id;
  };

  return (
    <div>
      <PageHeader
        title={t("devices.title")}
        subtitle={all.length > 0 ? t("devices.subtitle", { count: all.length, online }) : undefined}
        actions={
          <>
            {isAdmin && !pairingOpen && (
              <PageHeaderButton
                icon={Radio}
                label={t("devices.allowPairing")}
                onClick={() => void usePairing.getState().start()}
              />
            )}
            <div className="hidden sm:flex items-center gap-2 px-3 py-1.5 rounded-sm bg-primary-light text-primary">
              <Radio size={16} strokeWidth={1.5} />
              <span className="text-small font-medium">{list.length}</span>
            </div>
          </>
        }
      />

      {isAdmin && pairingOpen && <PairingStrip found={marked.length} />}
      {isAdmin && pairingError && <p className="text-small text-error mb-3">{pairingError}</p>}

      {tabs.length > 1 && (
        <div className="flex gap-1 mb-4 border-b border-border overflow-x-auto">
          <TabButton
            label={t("common.all")}
            count={all.length}
            active={shown === ALL_TAB}
            onClick={() => setTab(ALL_TAB)}
          />
          {tabs.map((id) => (
            <TabButton
              key={id}
              label={labelOf(id)}
              count={all.filter((d) => d.integrationId === id).length}
              active={shown === id}
              onClick={() => setTab(id)}
            />
          ))}
        </div>
      )}

      {loadError && all.length === 0 ? (
        <div className="flex flex-col items-center justify-center py-20 text-center">
          <div className="w-16 h-16 rounded-full bg-error/10 flex items-center justify-center mb-4">
            <Radio size={28} strokeWidth={1.5} className="text-error" />
          </div>
          <h3 className="text-lead font-medium text-text mb-1">{t("devices.error.title")}</h3>
          <p className="text-small text-text-secondary max-w-[320px] mb-4">{loadError}</p>
          <button
            type="button"
            onClick={() => void useDevices.getState().fetchDevices()}
            className="px-4 py-2 bg-primary-fill text-white text-small font-medium rounded-sm hover:bg-primary-fill-hover transition-colors duration-150 ease-out"
          >
            {t("common.retry")}
          </button>
        </div>
      ) : (
        <>
          {loadError && <p className="text-small text-error mb-3">{loadError}</p>}
          {all.length === 0 ? (
            <div className="flex flex-col items-center justify-center py-20 text-center">
              <div className="w-16 h-16 rounded-full bg-border-light flex items-center justify-center mb-4">
                <Radio size={28} strokeWidth={1.5} className="text-text-tertiary" />
              </div>
              <h3 className="text-lead font-medium text-text mb-1">{t("devices.empty.title")}</h3>
              {isAdmin && (
                <p className="text-small text-text-secondary max-w-[320px]">
                  {t("devices.empty.message")}
                </p>
              )}
            </div>
          ) : (
            <DeviceList
              devices={list}
              newIds={marked}
              onSetup={isAdmin ? (d) => setSetup(d.id) : undefined}
            />
          )}
        </>
      )}
      {setup && marked.includes(setup) && devices[setup] && (
        <SetupModal device={devices[setup]} onClose={() => setSetup(null)} />
      )}
    </div>
  );
}
