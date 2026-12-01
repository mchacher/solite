// Ported from Sowel ui/src/components/dashboard/WidgetIcons.tsx (commit e706a146), the drawings
// unchanged. Cuts: every drawing of a family the box does not serve (awning, gate, water leak,
// smoke, CO2, pressure, pool, air compressor, 3D printer, sliding gate, garage door); kept: the
// light bulb, the shutter, the thermometer, the multi-sensor and its humidity, luminosity, motion
// and contact variants, the plug, (spec 084) the water heater, the heater and the water valve, and
// (spec 091) the energy meter.
/**
 * Shared SVG icons for dashboard widgets (4-zone layout).
 * All icons: 96x96 rendered, viewBox 0 0 56 56, className="text-illu", currentColor.
 *
 * Each icon uses useId() to generate unique gradient IDs, avoiding
 * cross-instance bleeding when multiple SVGs share the same page.
 */
import { useId } from "react";

export function LightBulbIcon({ on }: { on: boolean }) {
  const id = useId();
  const glassGrad = `bulb-glass-${id}`;
  const baseGrad = `bulb-base-${id}`;

  return (
    <svg
      width="120"
      height="120"
      viewBox="0 0 56 56"
      fill="none"
      className={on ? "text-active" : "text-illu"}
    >
      <defs>
        <linearGradient id={glassGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={on ? 0.4 : 0.08} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={on ? 0.2 : 0.04} />
        </linearGradient>
        <linearGradient id={baseGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.35" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.2" />
        </linearGradient>
      </defs>

      {on && <circle cx="28" cy="20" r="18" fill="currentColor" opacity="0.08" />}

      <path
        d="M28 4C21.4 4 16 9.4 16 16c0 4.2 2.1 7.9 5.3 10.1L22 28.5v4a2 2 0 002 2h8a2 2 0 002-2v-4l.7-2.4C37.9 23.9 40 20.2 40 16c0-6.6-5.4-12-12-12z"
        fill={`url(#${glassGrad})`}
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity={on ? 0.6 : 0.3}
      />

      <path
        d="M22 11c1.5-2.5 3.8-4.5 6-4.5.8 0 .6.4-.2.8-2 1.2-4 3.5-5 6.5-.3.8-.8.5-.8-2.8z"
        fill="currentColor"
        opacity={on ? 0.2 : 0.08}
      />

      {on && (
        <>
          <path
            d="M25 18c0-1.8 1.5-3.2 3-3.2s3 1.4 3 3.2"
            stroke="currentColor"
            strokeWidth="0.8"
            strokeOpacity="0.45"
            fill="none"
            strokeLinecap="round"
          />
          <path
            d="M25.5 20.5c0-1.2 1.2-2.2 2.5-2.2s2.5 1 2.5 2.2"
            stroke="currentColor"
            strokeWidth="0.7"
            strokeOpacity="0.3"
            fill="none"
            strokeLinecap="round"
          />
        </>
      )}

      <rect x="22" y="34.5" width="12" height="2.5" rx="1" fill={`url(#${baseGrad})`} />
      <rect x="23" y="38" width="10" height="2" rx="0.8" fill={`url(#${baseGrad})`} opacity="0.8" />
      <rect x="24" y="41" width="8" height="2" rx="1" fill={`url(#${baseGrad})`} opacity="0.6" />

      {on && (
        <g stroke="currentColor" strokeLinecap="round" strokeOpacity="0.3">
          <line x1="28" y1="0" x2="28" y2="2.5" strokeWidth="1.2" />
          <line x1="7" y1="16" x2="9.5" y2="16" strokeWidth="1.2" />
          <line x1="46.5" y1="16" x2="49" y2="16" strokeWidth="1.2" />
          <line x1="12.5" y1="6" x2="14.5" y2="8" strokeWidth="1" strokeOpacity="0.2" />
          <line x1="43.5" y1="6" x2="41.5" y2="8" strokeWidth="1" strokeOpacity="0.2" />
        </g>
      )}
    </svg>
  );
}

export function ShutterWidgetIcon({ level }: { level: number | null }) {
  const id = useId();
  const slatGradId = `shutter-slat-${id}`;
  const glassId = `shutter-glass-${id}`;

  const slatCount =
    level === null
      ? 7
      : level === 0
        ? 7
        : level === 25
          ? 5
          : level === 50
            ? 4
            : level === 75
              ? 2
              : 1;

  const winX = 4;
  const winY = 10;
  const winW = 48;
  const winH = 42;
  const slatX = winX + 2;
  const slatW = winW - 4;
  const slatH = 4.5;
  const slatGap = 1;
  const slatStartY = winY + 2;
  const slatTotalH = slatCount * (slatH + slatGap);

  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      <defs>
        <linearGradient id={slatGradId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.65" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.45" />
        </linearGradient>
        <linearGradient id={glassId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.04" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.08" />
        </linearGradient>
      </defs>

      <rect
        x={winX}
        y={winY - 5}
        width={winW}
        height="6"
        rx="3"
        fill="currentColor"
        opacity="0.2"
      />

      <rect
        x={winX}
        y={winY}
        width={winW}
        height={winH}
        rx="2"
        stroke="currentColor"
        strokeWidth="1.2"
        fill={`url(#${glassId})`}
      />

      <line
        x1="28"
        y1={winY + 1}
        x2="28"
        y2={winY + winH - 1}
        stroke="currentColor"
        strokeWidth="0.6"
        opacity="0.1"
      />
      <line
        x1={winX + 1}
        y1={winY + winH / 2}
        x2={winX + winW - 1}
        y2={winY + winH / 2}
        stroke="currentColor"
        strokeWidth="0.6"
        opacity="0.1"
      />

      {Array.from({ length: slatCount }).map((_, i) => (
        <rect
          key={i}
          x={slatX}
          y={slatStartY + i * (slatH + slatGap)}
          width={slatW}
          height={slatH}
          rx="1"
          fill={`url(#${slatGradId})`}
        />
      ))}

      {slatCount > 0 && (
        <rect
          x={slatX}
          y={slatStartY + slatTotalH - slatH - slatGap}
          width={slatW}
          height={slatH + 1}
          rx="1.5"
          fill="currentColor"
          opacity="0.55"
        />
      )}
    </svg>
  );
}

export function ThermometerIcon({ warm, level }: { warm: boolean; level?: number }) {
  const id = useId();
  const tubeGrad = `thermo-tube-${id}`;
  const fillGrad = `thermo-fill-${id}`;
  const clipId = `thermo-clip-${id}`;

  // Geometry: narrow tube + bulb with explicit center
  const cx = 28;
  const tubeHW = 3.5; // tube half-width
  const tubeTop = 6;
  const bulbCy = 42; // explicit bulb center
  const bulbR = 9;

  // Junction Y: where tube sides meet the bulb circle
  const junctionY = (hw: number, r: number) => bulbCy - Math.sqrt(r * r - hw * hw);

  // Outer path
  const oL = cx - tubeHW;
  const oR = cx + tubeHW;
  const oJy = junctionY(tubeHW, bulbR);
  const outlinePath = [
    `M${oL} ${tubeTop + tubeHW}`,
    `A${tubeHW} ${tubeHW} 0 0 1 ${oR} ${tubeTop + tubeHW}`,
    `L${oR} ${oJy}`,
    `A${bulbR} ${bulbR} 0 1 1 ${oL} ${oJy}`,
    `Z`,
  ].join(" ");

  // Inner path (inset) - concentric with same bulb center
  const inset = 1.5;
  const iHW = tubeHW - inset;
  const iR2 = bulbR - inset;
  const iL = cx - iHW;
  const iR = cx + iHW;
  const iTop = tubeTop + inset;
  const iJy = junctionY(iHW, iR2);
  const innerPath = [
    `M${iL} ${iTop + iHW}`,
    `A${iHW} ${iHW} 0 0 1 ${iR} ${iTop + iHW}`,
    `L${iR} ${iJy}`,
    `A${iR2} ${iR2} 0 1 1 ${iL} ${iJy}`,
    `Z`,
  ].join(" ");

  // Mercury level
  const clampedLevel = level != null ? Math.max(0, Math.min(1, level)) : warm ? 0.6 : 0.3;
  const fillTop = iJy - clampedLevel * (iJy - iTop - 2);

  return (
    <svg
      width="120"
      height="120"
      viewBox="0 0 56 56"
      fill="none"
      className={warm ? "text-heat" : "text-illu"}
    >
      <defs>
        <linearGradient id={tubeGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.06" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.12" />
        </linearGradient>
        <linearGradient id={fillGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={warm ? 0.45 : 0.2} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={warm ? 0.7 : 0.4} />
        </linearGradient>
        {/* Clip mercury to the inset interior - gap between fill and outline */}
        <clipPath id={clipId}>
          <path d={innerPath} />
        </clipPath>
      </defs>

      {/* Glass outline */}
      <path
        d={outlinePath}
        fill={`url(#${tubeGrad})`}
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.3"
      />

      {/* Mercury: a full-width rect clipped to the outline - fills tube + bulb cleanly */}
      <rect
        x="0"
        y={fillTop}
        width="56"
        height={56 - fillTop}
        fill={`url(#${fillGrad})`}
        clipPath={`url(#${clipId})`}
      />

      {/* Tick marks */}
      <g stroke="currentColor" strokeWidth="0.8" strokeOpacity="0.15">
        <line x1={oR + 2} y1="14" x2={oR + 5} y2="14" />
        <line x1={oR + 2} y1="20" x2={oR + 5} y2="20" />
        <line x1={oR + 2} y1="26" x2={oR + 5} y2="26" />
        <line x1={oR + 2} y1="32" x2={oR + 5} y2="32" />
      </g>
    </svg>
  );
}

export function MultiSensorIcon() {
  const id = useId();
  const bodyGrad = `msensor-body-${id}`;

  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      <defs>
        <linearGradient id={bodyGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.12" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.06" />
        </linearGradient>
      </defs>

      {/* Sensor box body */}
      <rect
        x="14"
        y="14"
        width="28"
        height="28"
        rx="6"
        fill={`url(#${bodyGrad})`}
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.25"
      />

      {/* Sensor eye / lens */}
      <circle
        cx="28"
        cy="28"
        r="6"
        fill="currentColor"
        opacity="0.08"
        stroke="currentColor"
        strokeWidth="1"
        strokeOpacity="0.2"
      />
      <circle cx="28" cy="28" r="2.5" fill="currentColor" opacity="0.25" />

      {/* Signal waves (top-right) */}
      {[0, 1, 2].map((i) => (
        <path
          key={i}
          d={`M${38 + i * 4} ${8 - i * 2} Q${42 + i * 4} ${14 - i} ${38 + i * 4} ${20 - i * 2}`}
          stroke="currentColor"
          strokeWidth="1"
          strokeOpacity={0.25 - i * 0.06}
          fill="none"
          strokeLinecap="round"
        />
      ))}

      {/* LED indicator dot */}
      <circle cx="20" cy="20" r="1.5" fill="currentColor" opacity="0.3" />
    </svg>
  );
}

export function HumiditySensorIcon() {
  const id = useId();
  const dropGrad = `humidity-drop-${id}`;

  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      <defs>
        <linearGradient id={dropGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.1" />
          <stop offset="60%" stopColor="currentColor" stopOpacity="0.25" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.4" />
        </linearGradient>
      </defs>

      {/* Water drop */}
      <path
        d="M28 6 Q28 6 18 26 A12 12 0 0 0 38 26 Q28 6 28 6 Z"
        fill={`url(#${dropGrad})`}
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.3"
      />

      {/* Fill level line */}
      <path
        d="M20 30 Q24 28 28 30 Q32 32 36 30"
        stroke="currentColor"
        strokeWidth="0.8"
        strokeOpacity="0.2"
        fill="none"
      />

      {/* Shine */}
      <path
        d="M23 20 Q24 16 26 14"
        stroke="currentColor"
        strokeWidth="1"
        strokeOpacity="0.15"
        fill="none"
        strokeLinecap="round"
      />

      {/* Percentage hint - small drops */}
      <circle cx="22" cy="44" r="2" fill="currentColor" opacity="0.12" />
      <circle cx="28" cy="46" r="1.5" fill="currentColor" opacity="0.1" />
      <circle cx="34" cy="44" r="2" fill="currentColor" opacity="0.12" />
    </svg>
  );
}

export function LuminositySensorIcon() {
  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      {/* Sun body */}
      <circle
        cx="28"
        cy="28"
        r="10"
        fill="currentColor"
        fillOpacity="0.12"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.3"
      />
      <circle cx="28" cy="28" r="5" fill="currentColor" opacity="0.2" />

      {/* Rays */}
      {[0, 45, 90, 135, 180, 225, 270, 315].map((angle) => {
        const rad = (angle * Math.PI) / 180;
        const x1 = 28 + Math.cos(rad) * 14;
        const y1 = 28 + Math.sin(rad) * 14;
        const x2 = 28 + Math.cos(rad) * 19;
        const y2 = 28 + Math.sin(rad) * 19;
        return (
          <line
            key={angle}
            x1={x1}
            y1={y1}
            x2={x2}
            y2={y2}
            stroke="currentColor"
            strokeWidth={angle % 90 === 0 ? "1.5" : "1"}
            strokeOpacity={angle % 90 === 0 ? 0.3 : 0.18}
            strokeLinecap="round"
          />
        );
      })}

      {/* Lux indicator - small arcs */}
      <path
        d="M10 46 Q14 42 18 46"
        stroke="currentColor"
        strokeWidth="0.8"
        strokeOpacity="0.15"
        fill="none"
      />
      <path
        d="M38 46 Q42 42 46 46"
        stroke="currentColor"
        strokeWidth="0.8"
        strokeOpacity="0.15"
        fill="none"
      />
    </svg>
  );
}

export function PlugWidgetIcon({ on }: { on: boolean }) {
  return (
    <svg
      width="108"
      height="108"
      viewBox="0 0 24 24"
      fill="none"
      className={on ? "text-active" : "text-illu"}
    >
      {/* Glow when powered */}
      {on && <circle cx="12" cy="12" r="11" fill="currentColor" opacity="0.08" />}

      {/* Faceplate - rounded-square frame */}
      <path
        d="M2 12C2 7.28595 2 4.92893 3.46447 3.46447C4.92893 2 7.28595 2 12 2C16.714 2 19.0711 2 20.5355 3.46447C22 4.92893 22 7.28595 22 12C22 16.714 22 19.0711 20.5355 20.5355C19.0711 22 16.714 22 12 22C7.28595 22 4.92893 22 3.46447 20.5355C2 19.0711 2 16.714 2 12Z"
        fill="currentColor"
        fillOpacity={on ? 0.12 : 0.06}
        stroke="currentColor"
        strokeWidth="1.5"
        strokeOpacity={on ? 0.55 : 0.3}
      />

      {/* Recessed socket ring */}
      <circle
        cx="12"
        cy="12"
        r="6"
        fill="currentColor"
        fillOpacity={on ? 0.1 : 0.04}
        stroke="currentColor"
        strokeWidth="1.5"
        strokeOpacity={on ? 0.55 : 0.3}
      />

      {/* Pin holes */}
      <circle cx="10" cy="12" r="1" fill="currentColor" fillOpacity={on ? 0.9 : 0.55} />
      <circle cx="14" cy="12" r="1" fill="currentColor" fillOpacity={on ? 0.9 : 0.55} />
    </svg>
  );
}

export function MotionSensorIcon({ active }: { active: boolean }) {
  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      {/* Person silhouette; motion is activity, not "on": primary in both states (spec 196) */}
      <circle cx="22" cy="14" r="4" fill="currentColor" opacity="0.25" />
      <path
        d="M22 18 L22 30 M16 23 L28 23 M22 30 L16 40 M22 30 L28 40"
        stroke="currentColor"
        strokeWidth="2"
        strokeOpacity="0.25"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {/* Detection waves */}
      {[0, 1, 2].map((i) => (
        <path
          key={i}
          d={`M${34 + i * 5} ${16 + i * 2} Q${38 + i * 5} 28 ${34 + i * 5} ${40 - i * 2}`}
          stroke="currentColor"
          strokeWidth="1.2"
          strokeOpacity={active ? 0.35 - i * 0.08 : 0.12 - i * 0.03}
          fill="none"
          strokeLinecap="round"
        />
      ))}
    </svg>
  );
}

export function ContactSensorIcon({ open }: { open: boolean }) {
  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      {/* Door frame; open/closed is neutral, the drawing says it (spec 196) */}
      <rect
        x="8"
        y="6"
        width="18"
        height="44"
        rx="2"
        fill="currentColor"
        fillOpacity="0.06"
        stroke="currentColor"
        strokeWidth="1"
        strokeOpacity="0.2"
      />
      {/* Door */}
      <rect
        x={open ? "32" : "26"}
        y="6"
        width="18"
        height="44"
        rx="2"
        fill="currentColor"
        fillOpacity={open ? 0.08 : 0.1}
        stroke="currentColor"
        strokeWidth="1"
        strokeOpacity="0.25"
      />
      {/* Handle */}
      <circle cx={open ? 35 : 29} cy="28" r="1.5" fill="currentColor" opacity="0.3" />
      {/* Sensor dots */}
      <circle cx="24" cy="18" r="2" fill="currentColor" opacity={open ? 0.15 : 0.3} />
      <circle cx={open ? 32 : 28} cy="18" r="2" fill="currentColor" opacity={open ? 0.15 : 0.3} />
      {/* Gap indicator when open */}
      {open && (
        <line
          x1="28"
          y1="10"
          x2="28"
          y2="46"
          stroke="currentColor"
          strokeWidth="0.8"
          strokeOpacity="0.1"
          strokeDasharray="2 2"
        />
      )}
    </svg>
  );
}

/**
 * Spec 135 — water heater (chauffe-eau / cumulus). A wall tank with cold-in /
 * hot-out pipes and a water gauge. `on` (heating): amber (`text-active`) with a
 * warm glow and rising heat waves; off: neutral primary stroke.
 */
export function WaterHeaterIcon({ on }: { on: boolean }) {
  const id = useId();
  const bodyGrad = `wh-body-${id}`;
  const waterGrad = `wh-water-${id}`;

  return (
    <svg
      width="120"
      height="120"
      viewBox="0 0 56 56"
      fill="none"
      className={on ? "text-active" : "text-illu"}
    >
      <defs>
        <linearGradient id={bodyGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={on ? 0.22 : 0.1} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={on ? 0.12 : 0.05} />
        </linearGradient>
        <linearGradient id={waterGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={on ? 0.45 : 0.22} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={on ? 0.28 : 0.12} />
        </linearGradient>
      </defs>

      {on && <ellipse cx="28" cy="29" rx="20" ry="22" fill="currentColor" opacity="0.07" />}

      {/* Cold-in / hot-out pipes */}
      <g stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeOpacity="0.55">
        <path d="M22 9V5.5a2 2 0 012-2h1" fill="none" />
        <path d="M34 9V5.5a2 2 0 00-2-2h-1" fill="none" />
      </g>

      {/* Tank body */}
      <rect
        x="16"
        y="9"
        width="24"
        height="39"
        rx="10"
        fill={`url(#${bodyGrad})`}
        stroke="currentColor"
        strokeWidth="1.4"
        strokeOpacity={on ? 0.65 : 0.4}
      />

      {/* Water fill (lower ~55%) */}
      <path d="M16 27v11a10 10 0 0010 10h4a10 10 0 0010-10V27z" fill={`url(#${waterGrad})`} />

      {/* Heat waves (on) or gauge marks (off) */}
      {on ? (
        <g
          stroke="currentColor"
          strokeWidth="1.3"
          strokeLinecap="round"
          strokeOpacity="0.6"
          fill="none"
        >
          <path d="M24 36c0-2 2-2 2-4s-2-2-2-4" />
          <path d="M28 37c0-2 2-2 2-4s-2-2-2-4" />
          <path d="M32 36c0-2 2-2 2-4s-2-2-2-4" />
        </g>
      ) : (
        <g stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" strokeOpacity="0.3">
          <line x1="34.5" y1="16" x2="34.5" y2="18" />
          <line x1="34.5" y1="21" x2="34.5" y2="23" />
        </g>
      )}

      {/* Thermostat / status dot */}
      <circle cx="28" cy="20" r="2" fill="currentColor" opacity={on ? 0.8 : 0.4} />
    </svg>
  );
}

// ============================================================
// Heater icon — radiator for heater/fil pilote widgets
// ============================================================
export function HeaterWidgetIcon({ comfort }: { comfort: boolean }) {
  const id = useId();
  const finGrad = `heater-fin-${id}`;

  return (
    <svg
      width="120"
      height="120"
      viewBox="0 0 56 56"
      fill="none"
      className={comfort ? "text-heat" : "text-illu"}
    >
      <defs>
        <linearGradient id={finGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity={comfort ? 0.4 : 0.15} />
          <stop offset="100%" stopColor="currentColor" stopOpacity={comfort ? 0.25 : 0.08} />
        </linearGradient>
      </defs>

      <rect x="6" y="12" width="44" height="3" rx="1.5" fill="currentColor" opacity="0.25" />

      {[0, 1, 2, 3, 4, 5, 6].map((i) => (
        <rect key={i} x={9 + i * 6} y="16" width="4" height="24" rx="1" fill={`url(#${finGrad})`} />
      ))}

      <rect x="6" y="41" width="44" height="3" rx="1.5" fill="currentColor" opacity="0.25" />

      <rect x="10" y="44" width="3" height="4" rx="0.5" fill="currentColor" opacity="0.2" />
      <rect x="43" y="44" width="3" height="4" rx="0.5" fill="currentColor" opacity="0.2" />

      {comfort && (
        <g stroke="currentColor" strokeWidth="1" strokeLinecap="round" strokeOpacity="0.25">
          <path d="M16 8 Q18 5 16 2" fill="none" />
          <path d="M28 8 Q30 5 28 2" fill="none" />
          <path d="M40 8 Q42 5 40 2" fill="none" />
        </g>
      )}
    </svg>
  );
}

// ============================================================
// Water valve (widget) — gate valve with handle position + flow
// ============================================================
export function WaterValveWidgetIcon({ open }: { open: boolean }) {
  // Pipe horizontal across the bottom; valve body in the center; handle
  // horizontal when OPEN, vertical when CLOSED. Water flow visible only
  // when OPEN.
  return (
    <svg
      width="120"
      height="120"
      viewBox="0 0 56 56"
      fill="none"
      className={open ? "text-active" : "text-illu"}
    >
      {/* Pipe (horizontal) */}
      <rect
        x="4"
        y="32"
        width="48"
        height="10"
        rx="2"
        stroke="currentColor"
        strokeWidth="1.6"
        fill="var(--color-surface)"
      />
      {/* Flanges */}
      <line
        x1="9"
        y1="32"
        x2="9"
        y2="42"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />
      <line
        x1="47"
        y1="32"
        x2="47"
        y2="42"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
      />

      {/* Water flow inside the pipe (only when open) */}
      {open && (
        <>
          <path
            d="M12 37 Q16 35 20 37 T28 37 T36 37 T44 37"
            stroke="var(--illu-water)"
            strokeWidth="1.4"
            fill="none"
            strokeLinecap="round"
          />
          <path
            d="M12 39.5 Q16 37.5 20 39.5 T28 39.5 T36 39.5 T44 39.5"
            stroke="var(--illu-water)"
            strokeWidth="1.0"
            fill="none"
            strokeLinecap="round"
            strokeOpacity="0.5"
          />
        </>
      )}

      {/* Valve body (vertical extension) */}
      <rect
        x="22"
        y="20"
        width="12"
        height="14"
        rx="1"
        stroke="currentColor"
        strokeWidth="1.6"
        fill="var(--color-surface)"
      />

      {/* Stem */}
      <line
        x1="28"
        y1="10"
        x2="28"
        y2="22"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />

      {/* Handle: horizontal (open) / vertical (closed) */}
      {open ? (
        <rect
          x="14"
          y="8"
          width="28"
          height="4"
          rx="2"
          stroke="currentColor"
          strokeWidth="1.6"
          fill="currentColor"
          fillOpacity="0.18"
        />
      ) : (
        <rect
          x="26"
          y="2"
          width="4"
          height="16"
          rx="2"
          stroke="currentColor"
          strokeWidth="1.6"
          fill="currentColor"
          fillOpacity="0.18"
        />
      )}
    </svg>
  );
}

// ============================================================
// Energy meter icon (spec 091)
// ============================================================

export function EnergyMeterIcon() {
  const id = useId();
  const bodyGrad = `energy-body-${id}`;
  const screenGrad = `energy-screen-${id}`;

  return (
    <svg width="120" height="120" viewBox="0 0 56 56" fill="none" className="text-illu">
      <defs>
        <linearGradient id={bodyGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.12" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.06" />
        </linearGradient>
        <linearGradient id={screenGrad} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="currentColor" stopOpacity="0.2" />
          <stop offset="100%" stopColor="currentColor" stopOpacity="0.1" />
        </linearGradient>
      </defs>

      {/* Meter body */}
      <rect
        x="10"
        y="8"
        width="36"
        height="40"
        rx="4"
        fill={`url(#${bodyGrad})`}
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.25"
      />

      {/* Display screen */}
      <rect
        x="14"
        y="13"
        width="28"
        height="14"
        rx="2"
        fill={`url(#${screenGrad})`}
        stroke="currentColor"
        strokeWidth="0.8"
        strokeOpacity="0.15"
      />

      {/* kWh digits hint */}
      <text
        x="28"
        y="24"
        textAnchor="middle"
        fill="currentColor"
        opacity="0.45"
        fontSize="8"
        fontWeight="700"
        fontFamily="monospace"
      >
        kWh
      </text>

      {/* Lightning bolt */}
      <path
        d="M25 32 L29 32 L27 37 L31 37 L24 46 L26 40 L23 40 Z"
        fill="currentColor"
        opacity="0.35"
      />
    </svg>
  );
}
