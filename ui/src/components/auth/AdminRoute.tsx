// Ported from Sowel ui/src/components/auth/AdminRoute.tsx (Sowel commit e706a146). Changed: no
// router, so the redirect is the hash `#/dashboard` (Sowel's `<Navigate to="/dashboard" replace />`).
import { useEffect } from "react";
import { useAuth } from "../../store/useAuth";

/**
 * Guard of an administrator's page. Renders its children only for an administrator; a standard user
 * is sent to the dashboard. While `user` is momentarily null it renders nothing rather than
 * redirecting, so a real administrator is never bounced on a race.
 *
 * Defence in depth: the host already refuses every configuration write from a standard user.
 */
export function AdminRoute({ children }: { children: React.ReactNode }) {
  const user = useAuth((s) => s.user);
  const standard = user !== null && user.role !== "admin";
  useEffect(() => {
    if (standard) window.location.replace("#/dashboard");
  }, [standard]);
  if (!user || standard) return null;
  return <>{children}</>;
}
