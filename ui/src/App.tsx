import { useEffect, useState } from "react";
import { MobileDrawer, Sidebar } from "./components/layout/Sidebar";
import { TopBar } from "./components/layout/TopBar";
import { AttachedBanner } from "./components/layout/AttachedBanner";
import { SafeModeBanner } from "./components/layout/SafeModeBanner";
import { TopBarFrame } from "./components/layout/TopBarFrame";
import { NoRoomState, ZoneLoading, ZoneNotFound, ZonePage } from "./components/home/ZonePage";
import { DashboardPage } from "./pages/DashboardPage";
import { DevicesPage } from "./components/devices/DevicesPage";
import { DiscoveryPage } from "./components/discovery/DiscoveryPage";
import {
  adminPageFromHash,
  detailIdFromHash,
  detailOriginFromHash,
} from "./components/layout/admin-nav-items";
import { DeviceDetailPage } from "./components/devices/DeviceDetailPage";
import { EquipmentDetailPage } from "./components/equipments/EquipmentDetailPage";
import { EquipmentsPage } from "./components/equipments/EquipmentsPage";
import { PluginsPage } from "./components/plugins/PluginsPage";
import { HousePage } from "./components/house/HousePage";
import { SowelPage } from "./components/sowel/SowelPage";
import { VersionPage } from "./components/version/VersionPage";
import { ResourcesPage } from "./components/resources/ResourcesPage";
import { BackupPage } from "./components/backup/BackupPage";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { UpdateOverlay } from "./components/system/UpdateOverlay";
import { ZonesPage } from "./components/zones/ZonesPage";
import { ModesPage } from "./components/modes/ModesPage";
import { useTranslation } from "react-i18next";
import { LoginPage } from "./components/auth/LoginPage";
import { SetupPage } from "./components/auth/SetupPage";
import { AuthScreen } from "./components/auth/AuthScreen";
import { AdminRoute } from "./components/auth/AdminRoute";
import { SettingsPage } from "./pages/SettingsPage";
import { UsersPage } from "./pages/UsersPage";
import { BUTTON_SECONDARY } from "./components/ui/Modal";
import { useAuth } from "./store/useAuth";
import { connect, disconnect, useLive } from "./store/useLive";
import { useEquipments } from "./store/useEquipments";
import { useZoneAggregation } from "./store/useZoneAggregation";
import { useZones } from "./store/useZones";
import { useHomeSettings } from "./store/useHomeSettings";
import { useTimezone } from "./store/useTimezone";
import { useSowel } from "./store/useSowel";
import { useSupervisor } from "./store/useSupervisor";
import { chooseZone, flattenZones, zoneIdFromHash } from "./zones";

/** `location.hash`, followed through `hashchange`. */
function useHash(): string {
  const [hash, setHash] = useState(window.location.hash);
  useEffect(() => {
    const update = () => setHash(window.location.hash);
    window.addEventListener("hashchange", update);
    return () => window.removeEventListener("hashchange", update);
  }, []);
  return hash;
}

/**
 * What the page shows, from `GET /auth/status` and the session (spec 029, R9.1): the first-start
 * screen when the host has no account, the login screen without a session, else the home.
 */
export function App() {
  return (
    <>
      <Screen />
      {/* Above every page and the login screen: an update ends the session (spec 068, R2.5). */}
      <UpdateOverlay />
    </>
  );
}

function Screen() {
  const { t } = useTranslation();
  const loading = useAuth((s) => s.loading);
  const setupRequired = useAuth((s) => s.setupRequired);
  const isAuthenticated = useAuth((s) => s.isAuthenticated);
  const unreachable = useAuth((s) => s.unreachable);

  useEffect(() => {
    void useAuth.getState().checkStatus();
  }, []);

  if (unreachable) {
    return (
      <AuthScreen>
        <div className="card p-6 text-center">
          <p className="text-body text-error mb-4">{t("auth.unreachable")}</p>
          <button
            type="button"
            onClick={() => void useAuth.getState().checkStatus()}
            className={BUTTON_SECONDARY}
          >
            {t("auth.retry")}
          </button>
        </div>
      </AuthScreen>
    );
  }
  if (setupRequired) return <SetupPage />;
  if (loading || setupRequired === null) return null;
  if (!isAuthenticated) return <LoginPage />;
  return <Home />;
}

/**
 * The home screen: the sidebar of rooms and devices, and the page of the selected one. An empty
 * address and `#/dashboard` open the dashboard (spec 075), `#/zone/<id>` a room.
 */
function Home() {
  const tree = useZones((s) => s.tree);
  const zonesLoading = useZones((s) => s.loading);
  const zonesError = useZones((s) => s.error);
  const equipmentsError = useEquipments((s) => s.error);
  const error = zonesError ?? equipmentsError;
  const equipments = useEquipments((s) => s.equipments);
  const aggregation = useZoneAggregation((s) => s.data);
  const live = useLive((s) => s.status);
  // `#/settings` is My account; an old `?tab=` link is sent on by the page itself (spec 077).
  const hash = useHash();
  const hashId = zoneIdFromHash(hash);
  const page = adminPageFromHash(hash);
  // An equipment's or a device's page when the address carries an id; the list otherwise.
  const equipmentId = detailIdFromHash(hash, "equipments");
  const deviceId = detailIdFromHash(hash, "devices");
  const [menuOpen, setMenuOpen] = useState(false);

  // The stores fetch when the socket opens, the first time and after each reconnection. The
  // socket closes with the home: a session that ended must not keep it. The top bar's settings
  // are also read once now, as Sowel's AppLayout does, so the name shows even if /ws never opens.
  useEffect(() => {
    void useHomeSettings.getState().fetch();
    void useTimezone.getState().fetch();
    void useSowel.getState().fetch();
    // The safe-mode banner is the administrator's: the route is theirs (spec 092).
    if (useAuth.getState().user?.role === "admin") void useSupervisor.getState().fetch();
    connect();
    return disconnect;
  }, []);

  const flat = flattenZones(tree);
  const loaded = tree.length > 0 || (live === "open" && !zonesLoading);
  // The address names a zone that is gone (deleted elsewhere): Sowel's not-found card, not a silent
  // fallback to another zone.
  const zoneGone =
    loaded && !zonesError && hashId !== null && !flat.some((f) => f.zone.id === hashId);
  const zone = zoneGone ? null : chooseZone(flat, equipments, hashId);
  const onlyRoot = flat.length <= 1;

  return (
    <div className="flex h-dvh overflow-hidden bg-background text-text">
      <Sidebar zones={flat} activeId={zone?.id ?? null} page={page} />
      {menuOpen && (
        <MobileDrawer
          zones={flat}
          activeId={zone?.id ?? null}
          page={page}
          onClose={() => setMenuOpen(false)}
        />
      )}
      <div className="flex flex-col flex-1 min-w-0">
        <TopBarFrame>
          <TopBar onMenu={() => setMenuOpen(true)} zoneId={zone?.id ?? null} page={page} />
        </TopBarFrame>
        <SafeModeBanner />
        <AttachedBanner />
        <main className="flex-1 overflow-y-auto p-4 sm:p-6 min-w-0">
          {error && <p className="text-body text-error">{error}</p>}
          {/* A page that fails to render shows its error here, the navigation stays usable; another
              address clears it. */}
          <ErrorBoundary resetKey={hash}>
            {page === "dashboard" ? (
              <DashboardPage />
            ) : page === "devices" ? (
              <AdminRoute>
                {deviceId ? (
                  <DeviceDetailPage key={deviceId} deviceId={deviceId} />
                ) : (
                  <DevicesPage />
                )}
              </AdminRoute>
            ) : page === "equipments" ? (
              equipmentId ? (
                <EquipmentDetailPage
                  key={equipmentId}
                  equipmentId={equipmentId}
                  from={detailOriginFromHash(hash)}
                />
              ) : (
                <EquipmentsPage />
              )
            ) : page === "zones" ? (
              <ZonesPage />
            ) : page === "modes" ? (
              <ModesPage />
            ) : page === "settings" ? (
              <SettingsPage hash={hash} />
            ) : page === "discovery" ? (
              <AdminRoute>
                <DiscoveryPage hash={hash} />
              </AdminRoute>
            ) : page === "plugins" ? (
              <AdminRoute>
                <PluginsPage />
              </AdminRoute>
            ) : page === "backup" ? (
              <AdminRoute>
                <BackupPage />
              </AdminRoute>
            ) : page === "house" ? (
              <AdminRoute>
                <HousePage />
              </AdminRoute>
            ) : page === "sowel" ? (
              <AdminRoute>
                <SowelPage />
              </AdminRoute>
            ) : page === "version" ? (
              <AdminRoute>
                <VersionPage />
              </AdminRoute>
            ) : page === "resources" ? (
              <AdminRoute>
                <ResourcesPage />
              </AdminRoute>
            ) : page === "users" ? (
              <AdminRoute>
                <UsersPage />
              </AdminRoute>
            ) : zone ? (
              <ZonePage
                zone={zone}
                aggregate={aggregation[zone.id]}
                equipments={equipments.filter((e) => e.zoneId === zone.id)}
                allEquipments={equipments}
                onExecuteOrder={(id, alias, value) =>
                  useEquipments.getState().executeOrder(id, alias, value)
                }
                empty={onlyRoot && !equipments.some((e) => e.zoneId === zone.id)}
              />
            ) : zoneGone ? (
              <ZoneNotFound />
            ) : !loaded ? (
              !error && <ZoneLoading />
            ) : (
              !error && <NoRoomState />
            )}
          </ErrorBoundary>
        </main>
      </div>
    </div>
  );
}
