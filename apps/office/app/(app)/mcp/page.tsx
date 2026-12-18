"use client"
import { use, useEffect, useState } from "react"
import { useLocale } from "next-intl"
import { useSession } from "@sayla/api-client/auth"
import { useUsersWorkspaces } from "@sayla/api-client/endpoints/users"
import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"

type Line = {
  name: string
  product_id: string
  price: string
  currency: string
  quantity: string
}
type View = {
  client?: string
  clients?: string[]
  offline?: boolean
  /** What an approval would save: an order or one customer. */
  kind?: string
  preview?: Line[] | Record<string, string>
  customer?: { name: string | null }
  status?: string
  location?: string
}
export default function McpPage({
  searchParams,
}: {
  searchParams: Promise<{ connect?: string; review?: string }>
}) {
  const { connect, review } = use(searchParams)
  const workspaceId = useSession((s) => s.workspaceId)
  const token = useSession((s) => s.token)
  const workspaces = useUsersWorkspaces({ query: { enabled: !!token } })
  const name = workspaces.data?.data.find(
    (w) => w.id === workspaceId
  )?.display_name
  if (!token || !workspaceId || !name) return null
  const mode = connect ? "connect" : review ? "review" : "manage"
  const ticket = connect || review || ""
  return (
    <Decision
      key={JSON.stringify([workspaceId, mode, ticket])}
      {...{ workspaceId, token, name, mode, ticket }}
    />
  )
}

function Decision({
  workspaceId,
  token,
  name,
  mode,
  ticket,
}: {
  workspaceId: string
  token: string
  name: string
  mode: string
  ticket: string
}) {
  const locale = useLocale()
  const l = (en: string, nl: string, sw: string) =>
    locale === "nl" ? nl : locale === "sw" ? sw : en
  const [view, set] = useState<View>()
  const [busy, pending] = useState(false)
  async function send(command: string): Promise<View> {
    const response = await fetch("/api/mcp/office", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: "Bearer " + token,
      },
      body: JSON.stringify({ workspaceId, command, ticket, mode }),
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(45000),
    })
    if (!response.ok) {
      if (response.status === 409) return { status: "changed" }
      return {
        status:
          command === "approve" && response.status >= 500
            ? "uncertain"
            : "unavailable",
      }
    }
    return response.json()
  }
  useEffect(() => {
    let active = true
    void send("view")
      .then((v) => {
        if (active) set(v)
      })
      .catch(() => {
        if (active) set({ status: "unavailable" })
      })
    return () => {
      active = false
    }
    // Remount on every workspace or ticket change. Recheck on session changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [token, workspaceId, mode, ticket])
  async function decide(command: string) {
    if (busy) return
    pending(true)
    try {
      const result = await send(command)
      if (result.location) {
        window.location.replace(result.location)
        return
      }
      // Outcome messages depend on what was being reviewed.
      set({ ...result, kind: result.kind ?? view?.kind })
    } catch {
      set({
        status: command === "approve" ? "uncertain" : "unavailable",
        kind: view?.kind,
      })
    } finally {
      pending(false)
    }
  }
  const person = view?.kind === "customer"
  const lines = Array.isArray(view?.preview) ? view.preview : undefined
  const fields =
    person && view?.preview && !Array.isArray(view.preview)
      ? view.preview
      : undefined
  const labels: Record<string, string> = {
    type: l("Type", "Type", "Aina"),
    company_name: l("Company", "Bedrijf", "Kampuni"),
    first_name: l("First name", "Voornaam", "Jina la kwanza"),
    last_name: l("Last name", "Achternaam", "Jina la ukoo"),
    email: l("Email", "E-mail", "Barua pepe"),
    phone_number: l("Phone", "Telefoon", "Simu"),
  }
  const types: Record<string, string> = {
    business: l("Business", "Zakelijk", "Biashara"),
    personal: l("Person", "Particulier", "Mtu binafsi"),
  }
  const where = person
    ? l("Customers", "Klanten", "Wateja")
    : l("Orders", "Bestellingen", "Oda")
  const examples = [
    l("what can you do", "wat kun je doen", "unaweza kufanya nini"),
    l(
      "get product olive jacket",
      "zoek product olijfgroene jas",
      "tafuta bidhaa koti la kijani"
    ),
    l(
      "list products in the Jackets category",
      "toon producten in de categorie Jassen",
      "orodhesha bidhaa za kundi la Makoti"
    ),
    l(
      "check stock for olive jacket",
      "controleer voorraad van olijfgroene jas",
      "kagua akiba ya koti la kijani"
    ),
    l(
      "list open orders from this week",
      "toon open bestellingen van deze week",
      "orodhesha oda zilizo wazi za wiki hii"
    ),
    l(
      "list unpaid invoices",
      "toon onbetaalde facturen",
      "orodhesha ankara zisizolipwa"
    ),
    l(
      "prepare an order draft with 2 olive jackets",
      "maak een bestelconcept met 2 olijfgroene jassen",
      "andaa rasimu ya oda ya makoti 2 ya kijani"
    ),
  ]
  const messages: Record<string, string> = {
    saved: person
      ? l(
          "Customer saved. Add addresses and other details in Customers.",
          "Klant opgeslagen. Vul adressen en overige gegevens aan bij Klanten.",
          "Mteja amehifadhiwa. Ongeza anwani na maelezo mengine kwenye Wateja."
        )
      : l(
          "Draft saved. Review the final prices in Orders before confirming.",
          "Concept opgeslagen. Controleer de definitieve prijzen bij Bestellingen voordat je bevestigt.",
          "Rasimu imehifadhiwa. Hakiki bei za mwisho kwenye Oda kabla ya kuthibitisha."
        ),
    declined: l(
      "Proposal declined.",
      "Voorstel afgewezen.",
      "Pendekezo limekataliwa."
    ),
    disconnected: l(
      "Connections revoked for this workspace.",
      "Koppelingen voor deze werkruimte ingetrokken.",
      "Miunganisho imeondolewa katika eneo hili la kazi."
    ),
    uncertain: l(
      `The result is unknown. Check ${where} before trying again.`,
      `Resultaat onbekend. Controleer eerst ${where}.`,
      `Matokeo hayajulikani. Kagua ${where} kabla ya kujaribu tena.`
    ),
    changed: l(
      `This request has changed or was already used. Check ${where} before starting again.`,
      `Het verzoek is gewijzigd of al gebruikt. Controleer eerst ${where}.`,
      `Ombi limebadilika au limetumika. Kagua ${where} kwanza.`
    ),
    unavailable: l(
      "Request unavailable. Check your workspace, permissions and link expiry.",
      "Verzoek niet beschikbaar. Controleer werkruimte, rechten en geldigheid van de link.",
      "Ombi halipatikani. Hakiki eneo la kazi, ruhusa na muda wa kiungo."
    ),
    failed: l(
      "This could not be saved.",
      "Opslaan mislukt.",
      "Imeshindikana kuhifadhi."
    ),
  }
  return (
    <section className="mx-auto flex max-w-xl flex-col gap-5 rounded-2xl glass-strong p-6">
      <p className="text-sm text-muted-foreground">Sayla MCP · {name}</p>
      <h1 className="text-2xl font-medium">
        {mode === "connect"
          ? l("Connect to Sayla", "Koppelen met Sayla", "Unganisha na Sayla")
          : mode === "review"
            ? person
              ? l(
                  "Review new customer",
                  "Nieuwe klant controleren",
                  "Kagua mteja mpya"
                )
              : l(
                  "Review order draft",
                  "Bestelconcept controleren",
                  "Kagua rasimu ya oda"
                )
            : l("Your connections", "Je koppelingen", "Miunganisho yako")}
      </h1>
      <div aria-live="polite">
        {!view ? (
          l("Loading…", "Laden…", "Inapakia…")
        ) : view.status ? (
          <Notice title={messages[view.status] ?? messages.unavailable!} />
        ) : null}
      </div>
      {view && !view.status && (
        <>
          <strong>
            {view.client ||
              view.clients?.join(", ") ||
              l(
                "No active connections",
                "Geen actieve koppelingen",
                "Hakuna miunganisho inayotumika"
              )}
          </strong>
          {mode === "connect" && (
            <>
              <p>
                {l(
                  "Allow this client to read products, stock, purchasing, orders, sales, shipments, returns, customers and invoices within your permissions, and to propose orders and new customers. Customer names and invoice amounts are sent to this client. Only you can save a proposal in Office.",
                  "Sta toe dat deze app binnen je rechten producten, voorraad, inkoop, bestellingen, verkoop, zendingen, retouren, klanten en facturen leest en bestellingen en nieuwe klanten voorstelt. Klantnamen en factuurbedragen worden naar deze app gestuurd. Alleen jij kunt een voorstel in Office opslaan.",
                  "Ruhusu programu kusoma bidhaa, akiba, manunuzi, oda, mauzo, usafirishaji, marejesho, wateja na ankara kulingana na ruhusa zako, na kupendekeza oda na wateja wapya. Majina ya wateja na kiasi cha ankara hutumwa kwa programu hii. Ni wewe tu unayeweza kuhifadhi pendekezo katika Office."
                )}
              </p>
              <p>
                {view.offline
                  ? l(
                      "Access lasts up to seven days, including while you’re away.",
                      "De toegang duurt maximaal zeven dagen, ook als je afwezig bent.",
                      "Ufikiaji wa hadi siku saba, hata usipokuwepo."
                    )
                  : l(
                      "Access lasts up to one hour.",
                      "De toegang duurt maximaal één uur.",
                      "Ufikiaji wa hadi saa moja."
                    )}{" "}
                {l("Revoke at", "Trek in via", "Batilisha kwenye")}{" "}
                <a className="underline" href="/mcp">
                  Office /mcp
                </a>
                .
              </p>
            </>
          )}
          {mode === "review" && fields && (
            <>
              <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 break-words">
                {Object.entries(fields)
                  .filter(([key]) => labels[key])
                  .map(([key, value]) => (
                    <div className="contents" key={key}>
                      <dt className="text-muted-foreground">{labels[key]}</dt>
                      <dd>
                        {key === "type" ? (types[value] ?? value) : value}
                      </dd>
                    </div>
                  ))}
              </dl>
              <p>
                {l(
                  "Saving creates one customer with these details. Nothing else is changed.",
                  "Opslaan maakt één klant met deze gegevens aan. Verder verandert er niets.",
                  "Kuhifadhi kunaunda mteja mmoja mwenye maelezo haya. Hakuna kingine kinachobadilika."
                )}
              </p>
            </>
          )}
          {mode === "review" && lines && (
            <>
              {view.customer?.name && (
                <p>
                  {l("Customer", "Klant", "Mteja")}: {view.customer.name}
                </p>
              )}
              <ul>
                {lines.map((row) => (
                  <li
                    className="flex flex-col gap-1 border-b border-border py-3 break-words"
                    key={row.product_id}
                  >
                    <b>{row.name}</b>
                    <code className="text-xs">{row.product_id}</code>
                    <span>
                      {row.quantity} × {row.price} {row.currency}
                    </span>
                  </li>
                ))}
              </ul>
              <p>
                {l(
                  "Estimated unit prices exclude VAT. Saving creates an unconfirmed draft at current catalog prices in the default warehouse. No payment or shipment.",
                  "Geschatte stukprijzen zijn exclusief btw. Opslaan maakt een onbevestigd concept aan tegen de actuele catalogusprijzen in het standaardmagazijn. Geen betaling of verzending.",
                  "Makadirio ya bei ya kipande hayajumuishi VAT. Kuhifadhi kunaunda rasimu isiyothibitishwa kwa bei za sasa za katalogi katika ghala la msingi. Hakuna malipo wala usafirishaji."
                )}
              </p>
            </>
          )}
          {mode === "manage" ? (
            <>
              <h2 className="text-lg font-medium" id="mcp-ask">
                {l("What to ask", "Wat je kunt vragen", "Unachoweza kuuliza")}
              </h2>
              <p className="text-sm text-muted-foreground">
                {l(
                  "In ChatGPT or Claude, mention Sayla and say what you need. You only get the actions your permissions allow.",
                  "Noem Sayla in ChatGPT of Claude en zeg wat je nodig hebt. Je krijgt alleen de acties die je rechten toestaan.",
                  "Kwenye ChatGPT au Claude, taja Sayla na useme unachohitaji. Unapata tu vitendo ambavyo ruhusa zako zinaruhusu."
                )}
              </p>
              <ul aria-labelledby="mcp-ask" className="flex flex-col gap-1">
                {examples.map((example) => (
                  <li key={example}>
                    <code className="text-sm break-words">
                      @Sayla {example}
                    </code>
                  </li>
                ))}
              </ul>
              {!!view.clients?.length && (
                <Button
                  variant="outline"
                  disabled={busy}
                  onClick={() => decide("disconnect")}
                >
                  {l(
                    "Disconnect all in this workspace",
                    "Alle koppelingen hier intrekken",
                    "Ondoa miunganisho yote hapa"
                  )}
                </Button>
              )}
            </>
          ) : (
            <div className="flex flex-wrap gap-3">
              <Button
                variant="outline"
                disabled={busy}
                onClick={() => decide(mode === "review" ? "decline" : "deny")}
              >
                {l("Decline", "Weigeren", "Kataa")}
              </Button>
              <Button
                disabled={
                  busy || (mode === "review" && !lines?.length && !fields)
                }
                onClick={() => decide(mode === "review" ? "approve" : "allow")}
              >
                {mode === "review"
                  ? person
                    ? l(
                        "Approve and save customer",
                        "Goedkeuren en klant opslaan",
                        "Idhinisha na uhifadhi mteja"
                      )
                    : l(
                        "Approve and save draft",
                        "Goedkeuren en concept opslaan",
                        "Idhinisha na uhifadhi rasimu"
                      )
                  : l("Allow access", "Toestaan", "Ruhusu")}
              </Button>
            </div>
          )}
        </>
      )}
    </section>
  )
}
