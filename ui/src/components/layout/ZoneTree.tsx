// Spec 073: the root is Sowel's home entry, labelled with the root zone's name ("Maison" on a new box).
// Ported from Sowel ui/src/components/layout/SidebarZoneTree.tsx (Sowel commit 5da84dc1, UI
// 1.87.0). Changes (spec 069): the zones come as props, the links are `#/zone/<id>` hash links
// (decision D19: no router, no `NavLink`), `onPick` closes the phone's drawer, and the empty state
// is the page's. The same classes and icons: the root is a Home link, a deeper zone has a chevron
// that folds and unfolds its children (folded below the root, the branch of the active zone
// unfolded by itself), `Layers` for a zone with children, `DoorOpen` otherwise.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown, ChevronRight, DoorOpen, Home, Layers } from "lucide-react";
import type { ZoneWithChildren } from "../../types";
import type { FlatZone } from "../../zones";
import { hashForZone } from "../../zones";

export function ZoneTree({
  zones,
  activeId,
  onPick,
}: {
  zones: FlatZone[];
  activeId: string | null;
  /** Called after a zone is picked (the phone's drawer closes). */
  onPick?: () => void;
}) {
  const { t } = useTranslation();
  // No zone yet (the tree not read, or an empty one): Sowel's caption, as in its sidebar.
  if (zones.length === 0) {
    return (
      <div className="px-3 py-2">
        <p className="text-caption text-text-tertiary leading-tight">{t("zones.noZonesSidebar")}</p>
      </div>
    );
  }
  return (
    <div className="space-y-0.5">
      {zones
        .filter((f) => f.depth === 0)
        .map(({ zone }) => (
          <ZoneNode key={zone.id} zone={zone} depth={0} activeId={activeId} onPick={onPick} />
        ))}
    </div>
  );
}

interface NodeProps {
  zone: ZoneWithChildren;
  depth: number;
  activeId: string | null;
  onPick?: () => void;
}

function ZoneNode({ zone, depth, activeId, onPick }: NodeProps) {
  const { t } = useTranslation();
  // Open at the root, and where the active zone already is when the tree is first drawn.
  const [expanded, setExpanded] = useState(
    depth < 1 || (activeId !== null && hasZoneInTree(zone, activeId)),
  );
  const hasChildren = zone.children.length > 0;
  const isActive = activeId === zone.id;

  // Auto-expand when a child becomes active
  useEffect(() => {
    if (activeId && hasZoneInTree(zone, activeId)) setExpanded(true);
  }, [activeId, zone]);

  // The hash is set by hand: the same in every browser.
  const link = (e: { preventDefault: () => void }) => {
    e.preventDefault();
    window.location.hash = hashForZone(zone.id);
    onPick?.();
  };

  const children = zone.children.map((child) => (
    <ZoneNode key={child.id} zone={child} depth={depth + 1} activeId={activeId} onPick={onPick} />
  ));

  // The root: a section header, always open, not collapsible
  if (depth === 0) {
    return (
      <div>
        <a
          href={hashForZone(zone.id)}
          onClick={link}
          aria-current={isActive ? "page" : undefined}
          className={`flex items-center gap-2 px-3 py-1.5 min-w-0 rounded-sm mx-1 group transition-colors duration-150 ${isActive ? "bg-primary-light" : ""}`}
        >
          <Home
            size={14}
            strokeWidth={1.5}
            className={`flex-shrink-0 transition-colors ${isActive ? "text-primary" : "text-text group-hover:text-primary"}`}
          />
          <span
            className={`text-body font-medium transition-colors truncate ${isActive ? "text-primary" : "text-text group-hover:text-primary"}`}
          >
            {zone.name}
          </span>
        </a>
        {hasChildren && <div>{children}</div>}
      </div>
    );
  }

  return (
    <div>
      <div className="flex items-center gap-1" style={{ paddingLeft: `${8 + depth * 12}px` }}>
        {/* Expand/collapse */}
        <button
          type="button"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            if (hasChildren) setExpanded(!expanded);
          }}
          aria-expanded={hasChildren ? expanded : undefined}
          aria-label={t("app.toggleZone", { name: zone.name })}
          className={`flex-shrink-0 w-4 h-4 flex items-center justify-center rounded-sm ${
            hasChildren ? "text-text-tertiary hover:text-text-secondary" : "text-transparent"
          }`}
        >
          {hasChildren &&
            (expanded ? (
              <ChevronDown size={11} strokeWidth={1.5} />
            ) : (
              <ChevronRight size={11} strokeWidth={1.5} />
            ))}
        </button>

        {/* Zone link */}
        <a
          href={hashForZone(zone.id)}
          onClick={link}
          aria-current={isActive ? "page" : undefined}
          className={`
            flex-1 flex items-center gap-2 px-2 py-1.5 rounded-sm min-w-0
            text-small transition-colors duration-150 ease-out
            ${
              isActive
                ? "bg-primary-light text-primary font-medium"
                : "text-text-secondary hover:bg-border-light hover:text-text"
            }
          `}
        >
          <span className="flex-shrink-0">
            {hasChildren ? (
              <Layers size={15} strokeWidth={1.5} />
            ) : (
              <DoorOpen size={15} strokeWidth={1.5} />
            )}
          </span>
          <span className="truncate">{zone.name}</span>
        </a>
      </div>

      {/* Children */}
      {expanded && hasChildren && <div>{children}</div>}
    </div>
  );
}

function hasZoneInTree(zone: ZoneWithChildren, targetId: string): boolean {
  if (zone.id === targetId) return true;
  return zone.children.some((child) => hasZoneInTree(child, targetId));
}
