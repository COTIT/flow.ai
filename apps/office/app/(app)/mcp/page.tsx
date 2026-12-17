"use client"
import { use, useEffect, useState } from "react"
import { useLocale } from "next-intl"
import { useSession } from "@sayla/api-client/auth"
import { useUsersWorkspaces } from "@sayla/api-client/endpoints/users"
import { Button } from "@sayla/ui/components/button"
import { Notice } from "@sayla/ui/components/notice"

type View = {
  client?: string
  clients?: string[]
  offline?: boolean
  preview?: {
    name: string
    product_id: string
    price: string
    currency: string
    quantity: string
  }[]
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
      set(result)
    } catch {
      set({ status: command === "approve" ? "uncertain" : "unavailable" })
    } finally {
      pending(false)
    }
  }
  const messages: Record<string, string> = {
    saved: l(
      "Draft saved. Review the final prices in Orders before confirming.",
      "Concept opgeslagen. Controleer de prijzen bij Bestellingen voordat je bevestigt.",
      "Rasimu imehifadhiwa. Hakiki bei kwenye Oda kabla ya kuthibitisha."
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
      "The result is unknown. Check Orders before trying again.",
      "Resultaat onbekend. Controleer eerst Bestellingen.",
      "Matokeo hayajulikani. Kagua Oda kabla ya kujaribu tena."
    ),
    changed: l(
      "This request has changed or was already used. Check Orders before starting again.",
      "Het verzoek is gewijzigd of al gebruikt. Controleer eerst Bestellingen.",
      "Ombi limebadilika au limetumika. Kagua Oda kwanza."
    ),
    unavailable: l(
      "Request unavailable. Check your workspace, permissions and link expiry.",
      "Verzoek niet beschikbaar. Controleer werkruimte, rechten en geldigheid van de link.",
      "Ombi halipatikani. Hakiki eneo la kazi, ruhusa na muda wa kiungo."
    ),
    failed: l(
      "Draft could not be saved.",
      "Opslaan mislukt.",
      "Rasimu haikuhifadhiwa."
    ),
  }
  return (
    <section className="glass-strong mx-auto flex max-w-xl flex-col gap-5 rounded-2xl p-6">
      <p className="text-sm text-muted-foreground">Sayla MCP · {name}</p>
      <h1 className="text-2xl font-medium">
        {mode === "connect"
          ? l("Connect to Sayla", "Koppelen met Sayla", "Unganisha na Sayla")
          : mode === "review"
            ? l(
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
                "Hakuna miunganisho"
              )}
          </strong>
          {mode === "connect" && (
            <>
              <p>
                {l(
                  "Allow this client to read products, stock, order status and sales within your permissions, and propose orders. Only you can save a proposal in Office.",
                  "Sta toe dat deze app binnen je rechten producten, voorraad, bestelstatus en verkoop leest en bestellingen voorstelt. Alleen jij kunt het voorstel in Office opslaan.",
                  "Ruhusu programu kusoma bidhaa, akiba, hali ya oda na mauzo kulingana na ruhusa zako na kupendekeza oda. Ni wewe tu unayeweza kuhifadhi pendekezo katika Office."
                )}
              </p>
              <p>
                {view.offline
                  ? l(
                      "Access lasts up to seven days, including while you’re away.",
                      "Toegang tot zeven dagen, ook als je afwezig bent.",
                      "Ufikiaji wa hadi siku saba, hata usipokuwepo."
                    )
                  : l(
                      "Access lasts up to one hour.",
                      "Toegang tot één uur.",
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
          {mode === "review" && view.preview && (
            <>
              <ul>
                {view.preview.map((row) => (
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
                  "Geschatte prijzen zijn exclusief btw. Bewaar een onbevestigd concept met actuele prijzen in het standaardmagazijn. Geen betaling of verzending.",
                  "Makadirio ya bei hayajumuishi VAT. Hifadhi rasimu bila kuithibitisha kwa bei za sasa katika ghala la msingi. Hakuna malipo wala usafirishaji."
                )}
              </p>
            </>
          )}
          {mode === "manage" ? (
            !!view.clients?.length && (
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
            )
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
                disabled={busy || (mode === "review" && !view.preview?.length)}
                onClick={() => decide(mode === "review" ? "approve" : "allow")}
              >
                {mode === "review"
                  ? l(
                      "Approve and save draft",
                      "Goedkeuren en opslaan",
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
