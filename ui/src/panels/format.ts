/**
 * How the Dashboard writes a Stats reading, the calendar a month and the activity a time. Pure
 * functions only, so each rule is tested once in a table.
 *
 * A value is a `Readout`: the figure, drawn large, and the unit after it, drawn
 * small; together they read as one value ("13%").
 */

import type { ServiceHealth, StorageSpace } from '../link/protocol';

/** A value as the Dashboard draws it: `{ figure: '13', unit: '%' }` reads "13%". */
export interface Readout {
  readonly figure: string;
  readonly unit: string;
}

/** Shown in place of every value until the first reading arrives. Never 0 and never `UNAVAILABLE`. */
export const WAITING = '—';

/** Shown for a temperature or storage the Pi could not read. Never 0. */
export const UNAVAILABLE = 'Unavailable';

/**
 * Bytes in one GB of memory as the Dashboard counts it: 2^30, as `free -h`
 * does (an 8 GB Pi reads about 7.9). Not the storage unit: see `STORAGE_BYTES_PER_GB`.
 */
export const RAM_BYTES_PER_GB = 2 ** 30;

/**
 * Bytes in one GB of storage as the Dashboard counts it: 10^9, the unit drives
 * are sold in (the Pi's 256 GB drive reads 251). Not the memory unit: see `RAM_BYTES_PER_GB`.
 */
export const STORAGE_BYTES_PER_GB = 10 ** 9;

/**
 * The temperature at which the temperature meter is full, in degrees C: the
 * Pi 5 throttles its CPU at 85 °C.
 */
export const TEMPERATURE_METER_FULL_C = 85;

/** The readout of every value before the first reading. */
export const WAITING_READOUT: Readout = { figure: WAITING, unit: '' };

/** A load as a whole percent: `12.5` reads "13%". */
export function formatPercent(percent: number): Readout {
  return { figure: `${Math.round(percent)}`, unit: '%' };
}

/** Whole degrees C, or `UNAVAILABLE` for a missing reading. */
export function formatCelsius(celsius: number | null): Readout {
  if (celsius === null) {
    return { figure: UNAVAILABLE, unit: '' };
  }
  return { figure: `${Math.round(celsius)}`, unit: '°C' };
}

/** Memory bytes as GB (2^30 bytes) to one decimal place, without the unit: `2^30` gives `"1.0"`. */
export function formatRamGb(bytes: number): string {
  return (bytes / RAM_BYTES_PER_GB).toFixed(1);
}

/** RAM as "used / total GB", each to one decimal place; the used figure is the one drawn large. */
export function formatRam(usedBytes: number, totalBytes: number): Readout {
  return { figure: formatRamGb(usedBytes), unit: ` / ${formatRamGb(totalBytes)} GB` };
}

/**
 * The bytes in use: total minus available, so the blocks the filesystem keeps
 * in reserve count as used. Never below 0, even if available exceeds total.
 */
export function storageUsedBytes(space: StorageSpace): number {
  return Math.max(0, space.totalBytes - space.availableBytes);
}

/** Storage bytes as whole GB (10^9 bytes), without the unit: half a GB rounds up. */
export function formatStorageGb(bytes: number): string {
  return `${Math.round(bytes / STORAGE_BYTES_PER_GB)}`;
}

/**
 * Storage as "used / total GB" in whole GB, or `UNAVAILABLE` when the Pi could
 * not read its filesystem; the used figure is the one drawn large.
 */
export function formatStorage(space: StorageSpace | null): Readout {
  if (space === null) {
    return { figure: UNAVAILABLE, unit: '' };
  }
  return {
    figure: formatStorageGb(storageUsedBytes(space)),
    unit: ` / ${formatStorageGb(space.totalBytes)} GB`,
  };
}

/** Shown for a time or a count of an answer that was not observed. Never 0. */
export const NOT_MEASURED = 'not measured';

const MS_PER_S = 1000;
const S_PER_MIN = 60;

/** How long something of an answer took: `850` reads "850 ms", `8727` "8.7 s" and `65000` "1 min 5 s". */
export function formatDuration(ms: number | null): string {
  if (ms === null) {
    return NOT_MEASURED;
  }
  if (ms < 1) {
    return 'under 1\u00a0ms';
  }
  if (ms < MS_PER_S) {
    return `${ms}\u00a0ms`;
  }
  // Rounded first: 59,960 ms is a minute, not "60.0 s".
  const tenths = Math.round(ms / (MS_PER_S / 10));
  if (tenths < S_PER_MIN * 10) {
    return `${(tenths / 10).toFixed(1)}\u00a0s`;
  }
  const whole = Math.round(ms / MS_PER_S);
  const left = whole % S_PER_MIN;
  return `${Math.floor(whole / S_PER_MIN)}\u00a0min${left === 0 ? '' : ` ${left}\u00a0s`}`;
}

const COUNT = new Intl.NumberFormat('en-US');

/** How many: `45185` reads "45,185". */
export function formatCount(count: number | null): string {
  return count === null ? NOT_MEASURED : COUNT.format(count);
}

/** A service's health as a word, so it never relies on colour alone. */
export function formatHealth(health: ServiceHealth): string {
  return health === 'up' ? 'Up' : 'Down';
}

/**
 * Jarvis's words with every number kept on the same line as the word after it,
 * so "Friday 1 January" breaks before the 1 and "10:00 AM to 11:30 AM" never before an AM.
 */
export function keepNumbersWhole(text: string): string {
  return text.replace(/(?<=\d) /g, '\u00a0');
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/** The name of a month Jarvis has not sent yet, in the words of its title: "2027-01" reads "January 2027". */
export function monthName(month: string): string {
  const [year, number] = month.split('-');
  return `${MONTHS[Number(number) - 1] ?? ''} ${year ?? ''}`;
}

/** How full a meter is, 0 to 1: `value / full`, clamped. A `full` of 0 or less gives 0. */
export function meterFraction(value: number, full: number): number {
  if (!(full > 0)) {
    return 0;
  }
  return Math.min(1, Math.max(0, value / full));
}
