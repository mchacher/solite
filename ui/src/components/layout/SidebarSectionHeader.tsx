// Ported from Sowel ui/src/components/layout/SidebarSectionHeader.tsx (Sowel commit 5da84dc1, UI
// 1.87.0), classes unchanged. Changes: a hash link instead of `NavLink` (Solite has no router, the
// caller gives `active`), no collapsed mode.
import type { ReactNode } from "react";
import { ChevronDown, ChevronRight } from "lucide-react";

interface SidebarSectionHeaderProps {
  /** Hash address the header links to. If omitted, renders as a non-link <button>. */
  to?: string;
  label: string;
  icon: ReactNode;
  /** Am I the active leaf (full pill background)? */
  active?: boolean;
  /**
   * When true, a sub-item carries the leaf: the header shows in "parent" style (primary text and
   * icon, no background), so the header and the sub-item do not highlight together.
   */
  subActive?: boolean;
  /** When defined, renders an expand chevron. */
  expanded?: boolean;
  /** Trailing element shown next to the chevron. */
  badge?: ReactNode;
  onClick?: () => void;
}

function headerClasses(isInSection: boolean, isLeaf: boolean): string {
  const base =
    "flex items-center gap-2 px-3 py-1.5 w-full rounded-sm text-left transition-colors duration-150 ease-out";
  const state = isLeaf ? "bg-primary-light" : isInSection ? "" : "hover:bg-background";
  return `${base} ${state}`.trim();
}

export function SidebarSectionHeader({
  to,
  label,
  icon,
  active,
  subActive,
  expanded,
  badge,
  onClick,
}: SidebarSectionHeaderProps) {
  // subActive forces the parent style: the visible sub-item carries the leaf.
  const isLeaf = subActive ? false : (active ?? false);
  const isInSection = subActive ? true : isLeaf;
  const content = (
    <>
      <span
        className={`flex-shrink-0 relative ${isInSection ? "text-primary" : "text-text-secondary"}`}
      >
        {icon}
      </span>
      <span
        className={`text-body font-medium transition-colors truncate ${isInSection ? "text-primary" : "text-text-secondary"}`}
      >
        {label}
      </span>
      {(badge !== undefined || expanded !== undefined) && (
        <span className="ml-auto flex items-center gap-1 flex-shrink-0">
          {badge}
          {expanded !== undefined &&
            (expanded ? (
              <ChevronDown size={12} strokeWidth={1.5} className="text-text-tertiary" />
            ) : (
              <ChevronRight size={12} strokeWidth={1.5} className="text-text-tertiary" />
            ))}
        </span>
      )}
    </>
  );

  if (to) {
    return (
      <a
        href={to}
        onClick={(e) => {
          e.preventDefault();
          window.location.hash = to;
          onClick?.();
        }}
        aria-current={isLeaf ? "page" : undefined}
        className={headerClasses(isInSection, isLeaf)}
      >
        {content}
      </a>
    );
  }
  return (
    <button
      type="button"
      onClick={onClick}
      aria-expanded={expanded}
      className={`${headerClasses(isInSection, isLeaf)} cursor-pointer`}
    >
      {content}
    </button>
  );
}
