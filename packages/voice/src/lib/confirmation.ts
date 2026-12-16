const prefixes: Record<string, string> = {
  en: "Confirm action",
  nl: "Bevestig actie",
  sw: "Thibitisha kitendo",
}

/** This names one current proposal; it does not prove the user heard a readback. */
export function confirmationPhrase(
  code: string,
  locale: string,
  kind: "action" | "batch" = "action"
): string | null {
  if (!Object.hasOwn(prefixes, locale)) return null
  const prefix =
    kind === "batch"
      ? (
          {
            en: "Confirm batch",
            nl: "Bevestig reeks",
            sw: "Thibitisha kundi",
          } as Record<string, string>
        )[locale]
      : prefixes[locale]
  return prefix && /^[0-9]{6}$/.test(code) ? `${prefix} ${code}` : null
}

// Acknowledgments and common questions about the existing card do not express
// a new intent. Match the whole utterance so appended corrections still withdraw it.
export function keepsReviewPending(text: string) {
  return /^(?:yes|okay|ok|what (?:will change|changes|does this mean|is this|happens next|is the total)|who is this for|how much|can you (?:explain|repeat) (?:this|that)|ja|oké|wat (?:verandert er|betekent dit|is dit|is het totaal)|voor wie is dit|hoeveel|ndiyo|sawa|nini kitabadilika|hii ni nini|hii ina maana gani|ni kiasi gani|ni ya nani)[.!?]*$/iu.test(
    text.trim().replace(/\s+/gu, " ")
  )
}

/** Only case and whitespace vary. Negation, extra words and spoken digit words fail closed. */
export function matchesSpokenConfirmation(
  text: string,
  code: string,
  locale: string,
  kind: "action" | "batch" = "action"
): boolean {
  const phrase = confirmationPhrase(code, locale, kind)
  if (!phrase) return false
  return (
    text.trim().replace(/\s+/gu, " ").toLocaleLowerCase(locale) ===
    phrase.toLocaleLowerCase(locale)
  )
}
