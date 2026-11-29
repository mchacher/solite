import { useEffect, useState } from "react";
import { LogOut, Shield, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { FlatZone } from "../../zones";
import {
  DASHBOARD_NAV_ITEM,
  groupAdminNavItems,
  isAdministrationPage,
  MODES_NAV_ITEM,
  SETTINGS_NAV_ITEM,
  visibleAdminNavItems,
  type AdminPage,
} from "./admin-nav-items";
import { SidebarItem } from "./SidebarItem";
import { SidebarSectionHeader } from "./SidebarSectionHeader";
import { SidebarSeparator } from "./SidebarSeparator";
import { SoliteLogo } from "./SoliteLogo";
import { ZoneTree } from "./ZoneTree";
import { useAuth } from "../../store/useAuth";
import { useRecipeUpdates } from "./useRecipeUpdates";
import { useUpdateAvailable } from "../../hooks/useUpdateAvailable";

/** The page shown: the dashboard, an administration page, or `null` for a room's page. */
export type Page = AdminPage;

type Zones = { zones: FlatZone[]; activeId: string | null; page?: Page | null };

function Brand() {
  return <SoliteLogo size={36} showWordmark className="min-w-0" />;
}

/**
 * The Administration block of Sowel's sidebar (spec 220): its title (Shield, chevron) toggles the
 * list of entries, under their group captions; the list is open whenever an administration page is
 * shown, and closed on a room's page until the title is pressed. The red dot (spec 073, R3): on
 * Version while a release can be installed, on the title while that or a recipe's newer version is
 * there; the Plugins entry keeps its count badge.
 */
function AdminSection({ page, onPick }: { page: Page | null; onPick?: () => void }) {
  const { t } = useTranslation();
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  const adminPage = isAdministrationPage(page);
  const [expanded, setExpanded] = useState(adminPage);
  // Spec 077: both hooks stay silent for a standard user (no read, no count, no dot).
  const recipeUpdateCount = useRecipeUpdates();
  const updateAvailable = useUpdateAvailable();
  useEffect(() => {
    if (adminPage) setExpanded(true);
  }, [adminPage]);
  return (
    <div>
      <SidebarSectionHeader
        label={t("nav.administration")}
        icon={
          <>
            <Shield size={16} strokeWidth={1.5} />
            {(updateAvailable || recipeUpdateCount > 0) && (
              <span
                data-testid="admin-update-dot"
                className="absolute -top-0.5 -right-0.5 w-2 h-2 bg-error rounded-full"
              />
            )}
          </>
        }
        active={adminPage && !expanded}
        subActive={adminPage && expanded}
        expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      />
      {expanded && (
        <div className="mt-0.5 ml-3 space-y-0.5">
          {groupAdminNavItems(visibleAdminNavItems(isAdmin)).map((group) => (
            <div key={group.id}>
              <div className="px-3 pt-2 pb-0.5 text-micro font-semibold text-text-tertiary">
                {t(group.labelKey)}
              </div>
              {group.items.map(({ to, page: entry, labelKey, icon: Icon }) => {
                const showBadge = entry === "plugins" && recipeUpdateCount > 0;
                const showDot = entry === "version" && updateAvailable;
                return (
                  <SidebarItem
                    key={entry}
                    to={to}
                    label={t(labelKey)}
                    icon={
                      <span className="relative">
                        <Icon size={16} strokeWidth={1.5} />
                        {showBadge && (
                          <span className="absolute -top-1 -right-1 w-2 h-2 bg-error rounded-full" />
                        )}
                        {showDot && (
                          <span
                            data-testid="version-update-dot"
                            className="absolute -top-1 -right-1 w-2 h-2 bg-error rounded-full"
                          />
                        )}
                      </span>
                    }
                    badge={
                      showBadge ? (
                        <span
                          data-testid="plugins-badge"
                          className="text-micro font-medium text-error bg-error/10 px-1.5 py-0.5 rounded-full"
                        >
                          {recipeUpdateCount}
                        </span>
                      ) : undefined
                    }
                    active={page === entry}
                    onClick={onPick}
                  />
                );
              })}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/**
 * What a standard user has in the phone's drawer where an administrator has the Administration
 * block: Topology and Equipments as plain links, with no title or caption (Sowel's drawer, spec
 * 076). On a desktop the block is not there at all.
 */
function ConsultationLinks({ page, onPick }: { page: Page | null; onPick?: () => void }) {
  const { t } = useTranslation();
  return (
    <>
      {visibleAdminNavItems(false).map(({ to, page: entry, labelKey, icon: Icon }) => (
        <SidebarItem
          key={entry}
          to={to}
          label={t(labelKey)}
          icon={<Icon size={16} strokeWidth={1.5} />}
          active={page === entry}
          onClick={onPick}
        />
      ))}
    </>
  );
}

/** Sowel's Settings entry, My account, for every role: above Log out (spec 077). */
function SettingsEntry({ page, onPick }: { page: Page | null; onPick?: () => void }) {
  const { t } = useTranslation();
  return (
    <SidebarSectionHeader
      to={SETTINGS_NAV_ITEM.to}
      label={t(SETTINGS_NAV_ITEM.labelKey)}
      icon={<SETTINGS_NAV_ITEM.icon size={16} strokeWidth={1.5} />}
      active={page === "settings"}
      onClick={onPick}
    />
  );
}

/** Ends the session: the host forgets it, the tokens are cleared, the login screen shows. */
function LogoutButton() {
  const { t } = useTranslation();
  return (
    <button
      type="button"
      onClick={() => void useAuth.getState().logout()}
      className="flex items-center gap-2 w-full px-3 py-1.5 mt-1 rounded-sm text-left text-text-secondary hover:bg-background hover:text-text transition-colors duration-150 ease-out"
    >
      <LogOut size={16} strokeWidth={1.5} className="flex-shrink-0" />
      <span className="text-body font-medium truncate">{t("auth.logout")}</span>
    </button>
  );
}

function Nav({
  zones,
  activeId,
  page,
  onPick,
  drawer = false,
}: Zones & { onPick?: () => void; drawer?: boolean }) {
  const { t } = useTranslation();
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  return (
    <nav aria-label={t("app.mainNav")} className="flex-1 min-h-0 flex flex-col">
      {/* Accueil (the dashboard), Maison with its rooms, then Modes, scroll alone; Administration
          and Log out stay pinned at the bottom, as Sowel's sidebar (spec 047, 073, 075). */}
      <div className="flex-1 min-h-0 overflow-y-auto py-3 px-2">
        <SidebarSectionHeader
          to={DASHBOARD_NAV_ITEM.to}
          label={t(DASHBOARD_NAV_ITEM.labelKey)}
          icon={<DASHBOARD_NAV_ITEM.icon size={16} strokeWidth={1.5} />}
          active={page === "dashboard"}
          onClick={onPick}
        />
        <SidebarSeparator />
        <ZoneTree zones={zones} activeId={page ? null : activeId} onPick={onPick} />
        <SidebarSeparator />
        <SidebarSectionHeader
          to={MODES_NAV_ITEM.to}
          label={t(MODES_NAV_ITEM.labelKey)}
          icon={<MODES_NAV_ITEM.icon size={16} strokeWidth={1.5} />}
          active={page === "modes"}
          onClick={onPick}
        />
      </div>
      <div className="border-t border-border-light py-2 px-2 min-h-0 overflow-y-auto">
        {isAdmin ? (
          <>
            <AdminSection page={page ?? null} onPick={onPick} />
            <SettingsEntry page={page ?? null} onPick={onPick} />
          </>
        ) : (
          <>
            <SettingsEntry page={page ?? null} onPick={onPick} />
            {drawer && <ConsultationLinks page={page ?? null} onPick={onPick} />}
          </>
        )}
        <LogoutButton />
      </div>
    </nav>
  );
}

/**
 * The navigation column, in the look of Sowel's sidebar: the mark with the wordmark, the zones.
 * Hidden below `md`, where the top bar's menu button opens the same column as a drawer (Sowel
 * hides its sidebar below `lg` and opens a drawer the same way).
 */
export function Sidebar({ zones, activeId, page }: Zones) {
  return (
    <aside className="hidden md:flex flex-col h-full w-[260px] bg-surface border-r border-border shrink-0">
      <div className="flex items-center h-[49px] px-4 border-b border-border-light">
        <Brand />
      </div>
      <Nav zones={zones} activeId={activeId} page={page} />
    </aside>
  );
}

/** The phone's drawer: the zone tree over a backdrop; picking a zone or the backdrop closes it. */
export function MobileDrawer({ zones, activeId, page, onClose }: Zones & { onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="fixed inset-0 z-50 md:hidden">
      <div className="absolute inset-0 bg-black/30" onClick={onClose} />
      <div
        role="dialog"
        aria-label={t("app.menu")}
        className="absolute inset-y-0 left-0 flex flex-col w-[280px] max-w-[85vw] bg-surface shadow-lg animate-slide-left"
      >
        <div className="flex items-center justify-between h-topbar px-4 border-b border-border-light">
          <div className="flex items-center min-w-0">
            <Brand />
          </div>
          <button
            onClick={onClose}
            aria-label={t("app.closeMenu")}
            className="p-1.5 rounded-sm text-text-tertiary hover:bg-border-light"
          >
            <X size={18} strokeWidth={1.5} />
          </button>
        </div>
        <Nav zones={zones} activeId={activeId} page={page} onPick={onClose} drawer />
      </div>
    </div>
  );
}
