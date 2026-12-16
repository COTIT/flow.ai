/**
 * Units, formats and time — business-rules §14.
 *
 * The client may format, convert display units, and sort an already-fetched
 * page. It may NOT compute aggregates, available-vs-committed supply,
 * coverage percentages, or any stored energy estimate (§11).
 */

import type { Money } from '@sayla/api-client/model'
import { formatMoney as formatMinor } from '@sayla/ui/lib/money'

import i18n from '@/i18n'

const HECTARES_PER_ACRE = 0.40468564224

export type AreaUnit = 'hectare' | 'acre'

/** timestamptz is stored UTC and displayed in the project's timezone. */
export const DISPLAY_TIMEZONE = 'Africa/Dar_es_Salaam'

/** Shown wherever a value is genuinely absent. Never rendered as 0. */
export const UNKNOWN = '—'

// en-GB gives "10 Sep 2026" and 24-hour time, which is what the surfaces use.
const LOCALE = 'en-GB'

export function hectaresToAcres(hectares: number): number {
  return hectares / HECTARES_PER_ACRE
}

export function acresToHectares(acres: number): number {
  return acres * HECTARES_PER_ACRE
}

function decimal(value: number, dp: number): string {
  return value.toLocaleString(LOCALE, {
    minimumFractionDigits: 0,
    maximumFractionDigits: dp,
  })
}

/**
 * Area is ALWAYS stored in hectares (the `hectares` domain). `area_unit` is a
 * display preference from country.default_area_unit. Conversion happens at the
 * edge only — an acre figure is never persisted.
 */
export function formatArea(hectares: number | null, unit: AreaUnit): string {
  if (hectares === null) return UNKNOWN
  const value = unit === 'acre' ? hectaresToAcres(hectares) : hectares
  const precision = value > 0 && value < 0.005 ? 4 : 2
  return `${decimal(value, precision)} ${unit === 'acre' ? 'ac' : 'ha'}`
}

export function formatPlotArea(hectares: number | null): string {
  if (hectares === null) return UNKNOWN
  return `${formatArea(hectares, 'acre')} · ${formatArea(hectares, 'hectare')}`
}

/** kg, 2 dp. */
export function formatKg(kg: number | null): string {
  return kg === null ? UNKNOWN : `${decimal(kg, 2)} kg`
}

/**
 * Up to 3 dp with trailing zeros dropped: "50.000" read as fifty thousand
 * (QA #8). The thousands separator is always a comma, never a dot.
 */
function trimmed(value: number): string {
  return value.toLocaleString(LOCALE, { maximumFractionDigits: 3 })
}

/**
 * kW, up to 3 dp. Capacity is PLANNED, never measured — callers must show the
 * capacity basis alongside this, which is why `basis` exists on the column.
 */
export function formatKw(kw: number | null): string {
  return kw === null ? UNKNOWN : `${trimmed(kw)} kW`
}

/** kWh, up to 3 dp. */
export function formatKwh(kwh: number | null): string {
  return kwh === null ? UNKNOWN : `${trimmed(kwh)} kWh`
}

/** A simultaneity factor ("0.800" or 0.8 → "0.8"), the same on Villages and the Tower. */
export function formatFactor(factor: string | number | null): string {
  if (factor === null || factor === '') return UNKNOWN
  const value = Number(factor)
  return Number.isFinite(value) ? trimmed(value) : String(factor)
}

/**
 * An API price (integer minor units) as text, or '—' when not set. Never through a float. The
 * currency code is always shown; every price is INDICATIVE and the caller labels it so.
 */
export function formatMoney(minor: number | bigint, decimals: number, currency: string, language: string): string {
  // The same voucher should have the same unit on the farmer and staff screens.
  const text = formatMinor(minor, decimals, currency, currency === 'TZS' ? 'en' : language)
  return currency === 'TZS' ? text.replace(/\.0+$/, '') : text
}

export function formatPrice(money: Money | null, language: string): string {
  return money ? formatMoney(money.minor, money.decimals, money.currency, language) : UNKNOWN
}

/** Percentages, 1 dp. */
export function formatPercent(pct: number | null): string {
  return pct === null ? UNKNOWN : `${decimal(pct, 1)}%`
}

const MONTHS_EN = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']

/**
 * Swahili months in full ("27 Novemba 2026"), read from the platform's Intl
 * (CLDR) data rather than typed here. Full, not short: CLDR's short Swahili
 * months ("Sep", "Mac", "Des") did not read as Swahili to the reviewer
 * (7 Dec 2026). Computed once: the twelve mid-month dates fall in the same
 * month in every timezone, so UTC is safe.
 */
const MONTHS_SW = Array.from({ length: 12 }, (_, month) =>
  new Intl.DateTimeFormat('sw', { month: 'long', timeZone: 'UTC' }).format(
    new Date(Date.UTC(2026, month, 15)),
  ),
)

/**
 * Month names for the active UI language. Read at call time, so a language
 * switch changes the next render; every screen that formats a date also calls
 * `useTranslation` and re-renders on the switch. Anything that is not Swahili
 * reads English, which is also what an unsupported language falls back to.
 */
function monthNames(language = i18n.resolvedLanguage): string[] {
  return language === 'sw' ? MONTHS_SW : MONTHS_EN
}

// Parts, not a formatted string: Intl's en-GB short month renders September as
// "Sept", which would disagree with formatPlainDate's "Sep" on the same
// screen. The month name comes from monthNames() so both formatters always
// agree.
const timestampParts = new Intl.DateTimeFormat('en-GB', {
  timeZone: DISPLAY_TIMEZONE,
  day: '2-digit',
  month: '2-digit',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
  hour12: false,
})

/**
 * A timestamptz, shown in Africa/Dar_es_Salaam (UTC+3 year round).
 *
 * The timezone matters: 21:30 UTC is the next day locally, so rendering in UTC
 * would report a capture as having happened a day earlier.
 */
export function formatTimestamp(iso: string | null, language = i18n.resolvedLanguage): string {
  if (!iso) return UNKNOWN
  const parsed = new Date(iso)
  if (Number.isNaN(parsed.getTime())) return UNKNOWN

  const parts: Record<string, string> = {}
  for (const part of timestampParts.formatToParts(parsed)) parts[part.type] = part.value

  const monthName = monthNames(language)[Number(parts.month) - 1]
  if (!monthName) return UNKNOWN
  return `${Number(parts.day)} ${monthName} ${parts.year}, ${parts.hour}:${parts.minute}`
}

/**
 * A plain `date` — harvest windows, planting dates.
 *
 * Formatted from its parts, with no Date parsing and no timezone anywhere near
 * it. Round-tripping '2026-09-01' through a timezone can move it to 31 August,
 * and shifting a harvest window by an offset moves a season.
 */
export function formatPlainDate(date: string | null): string {
  if (!date) return UNKNOWN
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(date)
  if (!match) return UNKNOWN
  const [, year, month, day] = match
  const monthName = monthNames()[Number(month) - 1]
  if (!monthName) return UNKNOWN
  return `${Number(day)} ${monthName} ${year}`
}

/**
 * A date Postgres has already written into one of its messages, with to_char:
 * "05 Sep 2026" or "05 Sep 2026 14:30", in English and in the project's
 * timezone. Re-read here so it follows the screen's language. Text that is not
 * that shape is returned as it came, never guessed at.
 */
export function localiseDbDate(text: string): string {
  const match = /^(\d{2}) ([A-Z][a-z]{2}) (\d{4})(?: (\d{2}:\d{2}))?$/.exec(text)
  if (!match) return text
  const [, day, month, year, time] = match
  const index = MONTHS_EN.indexOf(month)
  if (index === -1) return text
  const date = `${Number(day)} ${monthNames()[index]} ${year}`
  return time ? `${date}, ${time}` : date
}
