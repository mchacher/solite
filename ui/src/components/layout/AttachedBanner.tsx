// Solite's own (spec 064, D91): the line under the top bar while the box is attached to a Sowel.
import { Link2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useSowel } from "../../store/useSowel";
import { useAuth } from "../../store/useAuth";

export function AttachedBanner() {
  const { t } = useTranslation();
  const link = useSowel((s) => s.link);
  // The Sowel page is the administrator's (spec 077): everyone sees the banner, one link for them.
  const isAdmin = useAuth((s) => s.user?.role === "admin");
  if (!link?.attached) return null;
  const who = link.url ? `${link.name} (${link.url})` : (link.name ?? "Sowel");
  return (
    <div
      role="status"
      className="flex items-center gap-2 px-4 md:px-6 py-2 bg-primary-light text-small text-text border-b border-border-light"
    >
      <Link2 size={16} aria-hidden="true" />
      <span>{t("attached.banner", { name: who })}</span>
      {isAdmin && (
        <a href="#/sowel" className="ml-auto text-primary underline">
          {t("attached.manage")}
        </a>
      )}
    </div>
  );
}
