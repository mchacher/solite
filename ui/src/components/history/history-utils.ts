// Ported from Sowel ui/src/components/history/history-utils.ts (Sowel commit e706a146). Cut: the
// chart families, the series palette, the Analyse page's periods and the boolean labels (the box
// charts numeric measures of one series). Added: the "1y" range (spec 116, the box keeps a year).

export type TimeRange = "6h" | "24h" | "7d" | "30d" | "1y";

/** Display unit per data category (Sowel's table). Empty when the category carries none. */
export const CATEGORY_UNITS: Record<string, string> = {
  temperature: "°C",
  humidity: "%",
  pressure: "hPa",
  luminosity: "lx",
  power: "W",
  energy: "kWh",
  voltage: "V",
  current: "A",
  battery: "%",
  noise: "dB",
  co2: "ppm",
  rain: "mm",
  wind: "km/h",
  shutter_position: "%",
};

/** Convert a TimeRange to a relative "from" string for the API. */
export function rangeToFrom(range: TimeRange): string {
  switch (range) {
    case "6h":
      return "-6h";
    case "24h":
      return "-24h";
    case "7d":
      return "-168h"; // 7 * 24
    case "30d":
      return "-720h"; // 30 * 24
    case "1y":
      return "-365d";
  }
}

/** The longest gap (in ms) between two points the line still joins: 1 hour raw, 3 steps otherwise. */
export function maxGapMs(resolution: "raw" | "1h" | "1d"): number {
  switch (resolution) {
    case "raw":
      return 60 * 60 * 1000;
    case "1h":
      return 3 * 60 * 60 * 1000;
    case "1d":
      return 3 * 24 * 60 * 60 * 1000;
  }
}
