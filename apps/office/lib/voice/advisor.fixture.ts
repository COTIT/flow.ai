// Offline scenarios and expected plans for provider evaluation. No production matching rules.
const cases = [
  [
    "attention_advisor",
    "Where are we losing money?",
    "Waar verliezen we geld?",
    "Tunapoteza pesa wapi?",
  ],
  [
    "attention_advisor",
    "What can we do about it?",
    "Wat kunnen we eraan doen?",
    "Tufanye nini kuhusu hilo?",
  ],
  [
    "attention_advisor",
    "Which customers represent a concentration risk?",
    "Van welke klanten zijn we afhankelijk?",
    "Tunategemea wateja gani sana?",
  ],
  [
    "attention_advisor",
    "Which discounts need review?",
    "Welke kortingen verdienen aandacht?",
    "Ni punguzo gani tukague?",
  ],
  [
    "attention_advisor",
    "Which goods are sitting idle?",
    "Welke voorraad ligt stil?",
    "Ni bidhaa gani hazisogei?",
  ],
  [
    "attention_advisor",
    "Are we selling anything below cost?",
    "Verkopen we onder de kostprijs?",
    "Tunauza chini ya gharama?",
  ],
  [
    "attention_advisor",
    "Which supplier prices rose?",
    "Welke inkoopprijzen stegen?",
    "Bei gani za wasambazaji zimepanda?",
  ],
  [
    "attention_advisor",
    "What should I prioritize today?",
    "Wat heeft vandaag prioriteit?",
    "Nifanye nini kwanza leo?",
  ],
  [
    "attention_priorities",
    "Which invoices are overdue?",
    "Welke facturen zijn achterstallig?",
    "Ankara zipi zimechelewa?",
  ],
  [
    "attention_summary",
    "What is outstanding per currency?",
    "Wat staat open per valuta?",
    "Kiasi gani hakijalipwa kwa kila sarafu?",
  ],
  [
    "accounting_journals_list",
    "Show recent journal entries.",
    "Toon recente journaalposten.",
    "Onyesha maingizo ya jarida.",
  ],
  [
    "accounting_exceptions_list",
    "Which postings need reconciliation?",
    "Welke boekingen moeten worden afgestemd?",
    "Ni rekodi gani zinahitaji kulinganishwa?",
  ],
  [
    "supplier_bills_list",
    "Show supplier bills.",
    "Toon leveranciersfacturen.",
    "Onyesha bili za wasambazaji.",
  ],
  [
    "supplier_payments_list",
    "Which suppliers have we paid?",
    "Welke leveranciers zijn betaald?",
    "Tumewalipa wasambazaji gani?",
  ],
  [
    "purchase_orders_list",
    "Show purchase commitments.",
    "Toon inkoopverplichtingen.",
    "Onyesha maagizo ya ununuzi.",
  ],
  [
    "sales_returns_list",
    "Which sales were returned?",
    "Welke verkopen zijn geretourneerd?",
    "Ni mauzo gani yamerudishwa?",
  ],
  [
    "purchase_receipts_list",
    "What stock arrived on this order?",
    "Welke voorraad is ontvangen?",
    "Ni bidhaa gani zimepokelewa?",
  ],
  [
    "stocktakes_list",
    "Which counts should we check?",
    "Welke tellingen moeten we nakijken?",
    "Tukague hesabu zipi?",
  ],
  [
    "tax_profiles_list",
    "Which tax profiles exist?",
    "Welke belastingprofielen zijn er?",
    "Kuna wasifu gani wa kodi?",
  ],
  [
    "accounting_periods_list",
    "Which fiscal periods are open?",
    "Welke boekperioden zijn open?",
    "Ni vipindi gani vya fedha viko wazi?",
  ],
  [
    "accounting_accounts_list",
    "Show the chart of accounts.",
    "Toon het rekeningschema.",
    "Onyesha akaunti za leja.",
  ],
  [
    "purchase_returns_list",
    "What have we returned to suppliers?",
    "Wat ging retour naar leveranciers?",
    "Tumerudisha nini kwa wasambazaji?",
  ],
] as const
export const scenarios = cases.flatMap((first, i) =>
  cases.slice(i + 1).flatMap((second) =>
    ([1, 2, 3] as const).map((language) => ({
      text: first[language] + " " + second[language],
      reads: [...new Set([first[0], second[0]])].map((operationId) => ({
        operationId,
        arguments:
          operationId === "purchase_receipts_list"
            ? { path: { order: "0193f6b0-1c2d-7e3f-8a9b-0c1d2e3f4a5b" } }
            : {},
      })),
    }))
  )
)
