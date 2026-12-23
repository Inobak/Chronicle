// Automatic backup intervals, in minutes. Limits: schedule.rs.
import { i18n } from "./i18n.svelte.js";

export const INTERVALS = [15, 30, 60, 180, 360, 720, 1440];
export const UNITS = [["minute", 1], ["hour", 60], ["day", 1440]];
export const MIN_INTERVAL = 5;
export const MAX_INTERVAL = 30 * 1440;

/** Largest unit that gives a whole number: 180 → ["hour", 60]. */
export const splitInterval = (m) => UNITS.findLast(([, size]) => m % size === 0);

const format = (unit) => new Intl.NumberFormat(i18n.lang, { style: "unit", unit, unitDisplay: "long" });

export function intervalLabel(m) {
  const [unit, size] = splitInterval(m);
  return format(unit).format(m / size);
}

/** Name of a unit alone ("hours"), taken from a formatted number. */
export function unitLabel(unit) {
  const parts = format(unit).formatToParts(5);
  return parts.filter((p) => p.type === "unit").map((p) => p.value).join(" ").trim();
}
