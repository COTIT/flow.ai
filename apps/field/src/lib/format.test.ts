import { afterEach, describe, expect, test } from 'vitest'

import {
  DISPLAY_TIMEZONE,
  acresToHectares,
  formatArea,
  formatKg,
  formatFactor,
  formatKw,
  formatKwh,
  formatPrice,
  formatPercent,
  formatPlainDate,
  formatTimestamp,
  hectaresToAcres,
  localiseDbDate,
} from '@/lib/format'

const i18n = (await import('@/i18n')).default

describe('area', () => {
  // Storage is ALWAYS hectares. area_unit is a display preference only.
  test('hectares display as hectares', () => {
    expect(formatArea(1.8, 'hectare')).toBe('1.8 ha')
  })

  test('hectares convert for display in acres', () => {
    expect(formatArea(1, 'acre')).toBe('2.47 ac')
  })

  test('conversion round-trips within storage precision', () => {
    expect(acresToHectares(hectaresToAcres(1.8))).toBeCloseTo(1.8, 6)
  })

  test('zero is a real value, not a blank', () => {
    expect(formatArea(0.0001, 'hectare')).toBe('0.0001 ha')
    expect(formatArea(0.0001, 'acre')).toBe('0.0002 ac')
    expect(formatArea(0, 'hectare')).toBe('0 ha')
  })

  test('null area reads as unknown rather than zero', () => {
    expect(formatArea(null, 'hectare')).toBe('—')
  })
})

describe('weight, power, energy', () => {
  test('weight is kg at 2 dp', () => {
    expect(formatKg(4100)).toBe('4,100 kg')
    expect(formatKg(0)).toBe('0 kg')
  })

  // QA #8: "50.000 kW" read as fifty thousand. Up to 3 dp, trailing zeros dropped.
  test('power is kW without trailing zeros', () => {
    expect(formatKw(10.8)).toBe('10.8 kW')
    expect(formatKw(50)).toBe('50 kW')
    expect(formatKw(0.125)).toBe('0.125 kW')
    expect(formatKw(1500)).toBe('1,500 kW')
  })

  test('energy is kWh without trailing zeros', () => {
    expect(formatKwh(540)).toBe('540 kWh')
    expect(formatKwh(12.25)).toBe('12.25 kWh')
  })

  test('a simultaneity factor reads the same everywhere', () => {
    expect(formatFactor('0.800')).toBe('0.8')
    expect(formatFactor(0.8)).toBe('0.8')
    expect(formatFactor('1.000')).toBe('1')
    expect(formatFactor('0.625')).toBe('0.625')
    expect(formatFactor(null)).toBe('—')
    expect(formatFactor('')).toBe('—')
  })

  test('nulls read as unknown', () => {
    expect(formatKg(null)).toBe('—')
    expect(formatKw(null)).toBe('—')
    expect(formatKwh(null)).toBe('—')
  })
})

describe('money', () => {
  // Integer minor units plus an explicit currency code. Every price is
  // indicative — the caller is responsible for saying so.
  test('shows the amount with its currency code', () => {
    const text = formatPrice({ minor: 2200000000, currency: 'TZS', decimals: 2, currency_id: 'c1' }, 'en')
    expect(text.replace(/\s/g, ' ')).toBe('TZS 22,000,000.00')
  })

  test('a different currency is never assumed away', () => {
    expect(formatPrice({ minor: 150050, currency: 'USD', decimals: 2, currency_id: 'c2' }, 'en')).toBe('$1,500.50')
  })

  test('null reads as unknown', () => {
    expect(formatPrice(null, 'en')).toBe('—')
  })
})

describe('percentages', () => {
  test('one decimal place', () => {
    expect(formatPercent(62.222)).toBe('62.2%')
    expect(formatPercent(100)).toBe('100%')
  })

  test('null reads as unknown', () => {
    expect(formatPercent(null)).toBe('—')
  })
})

describe('timestamps', () => {
  test('displayed in the project timezone', () => {
    expect(DISPLAY_TIMEZONE).toBe('Africa/Dar_es_Salaam')
  })

  // Africa/Dar_es_Salaam is UTC+3 year round, so 21:30 UTC is the next day
  // locally. Getting this wrong shifts a capture date by a day.
  test('a late UTC timestamp shows the local date, not the UTC one', () => {
    expect(formatTimestamp('2026-09-09T21:30:00Z')).toBe('10 Sep 2026, 00:30')
  })

  test('an early UTC timestamp stays on the same local day', () => {
    expect(formatTimestamp('2026-09-10T06:00:00Z')).toBe('10 Sep 2026, 09:00')
  })

  test('null reads as unknown', () => {
    expect(formatTimestamp(null)).toBe('—')
  })
})

describe('plain dates', () => {
  // Harvest windows and planting dates are plain `date`. No timezone, NEVER
  // converted — shifting one by an offset moves a season.
  test('a plain date renders exactly as stored', () => {
    expect(formatPlainDate('2026-09-01')).toBe('1 Sep 2026')
  })

  test('the first of a month does not slip to the previous month', () => {
    expect(formatPlainDate('2026-01-01')).toBe('1 Jan 2026')
  })

  test('the last of a month does not slip forward', () => {
    expect(formatPlainDate('2026-09-30')).toBe('30 Sep 2026')
  })

  test('null reads as unknown', () => {
    expect(formatPlainDate(null)).toBe('—')
  })
})

/**
 * Dates read in the language of the screen. Numbers and units are the same in
 * `sw` and `en-GB` (CLDR: decimal point, comma grouping, kg/ha/kW), so month
 * names are the only part that changes.
 *
 * The Swahili months come from the platform's Intl data, not from a list typed
 * here, so nothing in this file is an invented Swahili word. They are CLDR's
 * full names (Januari … Desemba): the short ones ("Sep", "Mac", "Des") did not
 * read as Swahili to the reviewer. Microsoft's Tanzanian guide spells December
 * "Disemba"; that is recorded in docs/i18n-glossary.md.
 */
describe('dates in Swahili', () => {
  afterEach(async () => {
    await i18n.changeLanguage('en')
  })

  test('a plain date uses the Swahili month', async () => {
    await i18n.changeLanguage('sw')
    expect(formatPlainDate('2026-03-01')).toBe('1 Machi 2026')
    expect(formatPlainDate('2026-12-05')).toBe('5 Desemba 2026')
    expect(formatPlainDate('2026-11-27')).toBe('27 Novemba 2026')
  })

  test('a timestamp uses the Swahili month and keeps the project timezone', async () => {
    await i18n.changeLanguage('sw')
    expect(formatTimestamp('2026-05-09T21:30:00Z')).toBe('10 Mei 2026, 00:30')
  })

  // Full names, not CLDR's short ones: "Sep" reads as English to a Swahili
  // reader, and "Mac" or "Des" as nothing at all (reviewed 7 Dec 2026).
  test('every month is written out in full', async () => {
    await i18n.changeLanguage('sw')
    expect(formatPlainDate('2026-09-30')).toBe('30 Septemba 2026')
    expect(formatPlainDate('2026-01-02')).toBe('2 Januari 2026')
  })

  test('switching back to English restores English months', async () => {
    await i18n.changeLanguage('sw')
    await i18n.changeLanguage('en')
    expect(formatPlainDate('2026-03-01')).toBe('1 Mar 2026')
  })

  test('numbers and units do not change with the language', async () => {
    await i18n.changeLanguage('sw')
    expect(formatKg(1234.5)).toBe('1,234.5 kg')
    expect(formatKw(10.8)).toBe('10.8 kW')
  })

  test('an unknown language falls back to English months', async () => {
    await i18n.changeLanguage('fr')
    expect(formatPlainDate('2026-03-01')).toBe('1 Mar 2026')
  })
})

/**
 * Postgres writes dates into its own messages with to_char, in English:
 * "05 Sep 2026 14:30". The message is translated around it, so the date has to
 * follow the language as well or a Swahili sentence carries an English month.
 */
describe('dates the database has already written', () => {
  afterEach(async () => {
    await i18n.changeLanguage('en')
  })

  test('a date with a time reads as a timestamp', () => {
    expect(localiseDbDate('05 Sep 2026 14:30')).toBe('5 Sep 2026, 14:30')
  })

  test('a bare date reads as a plain date', () => {
    expect(localiseDbDate('03 Mar 2026')).toBe('3 Mar 2026')
  })

  test('the month follows the active language', async () => {
    await i18n.changeLanguage('sw')
    expect(localiseDbDate('03 Mar 2026')).toBe('3 Machi 2026')
    expect(localiseDbDate('12 Dec 2026 09:05')).toBe('12 Desemba 2026, 09:05')
  })

  // Anything else is left exactly as the database wrote it.
  test('text it does not recognise is returned unchanged', () => {
    expect(localiseDbDate('yesterday')).toBe('yesterday')
    expect(localiseDbDate('03 Xyz 2026')).toBe('03 Xyz 2026')
  })
})
