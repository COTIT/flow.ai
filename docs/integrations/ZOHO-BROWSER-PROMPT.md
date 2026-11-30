# Prompt for Claude in the browser: set up a Zoho Inventory test org

Paste everything below the line into Claude in Chrome. It does the setup clicks itself and stops only for sign-in/MFA, money/terms, and twice for secrets: you paste the client secret (and the client ID next to it) into `~/.verzo/live.env`, then run `~/.verzo/zoho-exchange.sh <data centre>`, which asks for the grant code without echo, exchanges it, and writes `LIVE_ZOHO_REFRESH_TOKEN=` into `live.env` (chmod 600) without printing any secret. It ends with a report you forward to the Verzo build session, which fills the non-secret `LIVE_ZOHO_*` values from it. Facts it relies on: `docs/integrations/facts/zoho-inventory.md`; plan: `docs/integrations/PLAN-ZOHO.md`.

---

You are setting up a **Zoho Inventory** test organization and an **API Console Self Client**, so a separate engineering session can run live integration tests (gates Z-L1..Z-L16) against it. **Do all the work yourself in my browser**: navigate, click, fill forms, create records. Record exactly what you see, and finish with the report in the format at the end.

## When to hand over to me (only these)
Do everything else without asking. Group hand-overs so I'm interrupted as few times as possible, and tell me exactly what to do and where.
- **Sign-in / MFA / sign-up identity:** when a sign-in, sign-up or verification page appears, stop and let me do it (name, email, password, phone or email code), then continue.
- **Money and terms:** before choosing any plan, starting a trial, or accepting terms or a contract, stop and tell me the option and the price shown. Continue after I answer. Never enter card details.
- **Secrets:** see rule 1. This happens 2 times in total (the Self Client's client secret, and the refresh token).

## Hard rules
1. **No secrets in chat or the report.** Never type, read aloud, screenshot or copy a client secret, grant code, refresh token, access token or password into chat, the report, or any field other than the one Zoho itself asks for.
   - When the Self Client's **Client Secret** is on screen, stop and tell me: "Add two lines to `~/.verzo/live.env`: `LIVE_ZOHO_CLIENT_ID=<the Client ID shown>` and `LIVE_ZOHO_CLIENT_SECRET=<paste the Client Secret>`." You may write the Client ID in chat (it is not a secret). Wait for my "done".
   - The **grant code** is valid only minutes and is exchanged for a refresh token on my laptop, not in the browser. When the code is on screen, stop and tell me: "In a terminal on this Mac run `~/.verzo/zoho-exchange.sh <dc>` now (`<dc>` = `com`, `eu`, `in`, `com.au` or `ca`, from Part A step 1), paste the code when it asks (it is hidden), and press Enter. It prints `stored LIVE_ZOHO_REFRESH_TOKEN …` on success or `failed: …` with Zoho's error name." If the account's data centre is `jp`, `com.cn` or `sa`, the script refuses it: say so and stop. Wait for my "done" or "failed" and record only that line's non-secret text (`api_domain`, `error`).
   - In the report write only "stored by user" for each secret.
2. **Choosing options.** Pick the cheapest option that meets the requirements below (the forever-free plan, or the free 14-day trial) and present it to me for the yes/no in one message. Never choose a paid plan.
3. **Facts only.** Write down the exact menu path and the exact on-screen label for every setting you change or read. If a screen does not match what I describe below, say so and record what you actually saw. Never guess an id, a label, a plan name or a limit.
4. **Least privilege.** The Self Client gets **READ scopes only** (listed in Part B). Never add `ZohoInventory.FullAccess.all` or any CREATE/UPDATE/DELETE scope.
5. **Test org only.** Use a new organization named `Verzo Test` (or the name I give). Never touch another Zoho organization I may have; record the organization id you used.

## Part A: Zoho Inventory organization

1. **Sign up** at `https://www.zoho.com/inventory/` (Sign up / Free trial). Hand over for identity. Record the **data centre** Zoho put the account in: the domain in the address bar after sign-in (`.com`, `.eu`, `.in`, `.com.au`, `.ca`, `.jp`, `.com.cn` or `.sa`) and the exact app URL.
2. **Organization profile:** name `Verzo Test`, a country, base currency, time zone. Record each exact value and label, and the **Organization ID** with the exact place the UI shows it.
3. **Plan:** open the subscription / plan page. Record the current plan name, trial end date, and, as shown on the plan or comparison screen, which plan includes (a) purchase approvals, (b) webhooks, (c) custom functions, (d) the API calls per day. Do not change the plan.
4. **Locations:** enable locations if offered; create a second location (`Verzo WH2`). Record both location names and ids (id is usually in the URL when a record is open).
5. **Test data** (record every id; the id is in the URL when a record is open):
   - 2 vendors, 1 customer, 3 inventory-tracked items with a unit, a purchase rate and an opening stock; one item with a reorder level above its stock.
   - Stock for 2 items in **both** locations (opening stock or an adjustment).
   - **WF-02 triad:** one purchase order with 2 lines (quantities 10 and 4), **issued**; a **purchase receive** for part of line 1 (e.g. 4 of 10) marked received; a **bill** created from that PO (or from the receive) for the received quantity. Record the PO status text exactly as the list and the detail page show it.
   - A second PO with a bill created **before** any receive (billed over received), and a third PO left as **draft**.
   - One **void** bill (create then void) on any PO.
   - **WF-05:** one sales order, confirmed, with a **package** and **shipment** (mark shipped or delivered) but **no invoice**; one sales order fully invoiced.
   - Record the status texts you see for each record.
6. **Webhooks:** only look. Open Settings → Automation (or wherever Zoho shows webhooks) and record whether creating a webhook is allowed on the current plan and the exact message if not. Create nothing.

## Part B: API Console Self Client

1. Open the Zoho API Console for the account's data centre (the OAuth page names `https://accounts.zoho.com/developerconsole` for the US; for other data centres use the matching accounts domain, and record the URL you actually ended on). Hand over for sign-in if asked.
2. **GET STARTED** → **Self Client** → **CREATE NOW** → **CREATE** → **OK**. Record the exact labels.
3. Record the **Client ID** (an identifier, not a secret). For the **Client Secret**, follow hard rule 1.
4. **Generate Code** tab:
   - Scope (comma-separated, exactly this):
     `ZohoInventory.settings.READ,ZohoInventory.purchaseorders.READ,ZohoInventory.purchasereceives.READ,ZohoInventory.bills.READ,ZohoInventory.items.READ,ZohoInventory.salesorders.READ,ZohoInventory.packages.READ,ZohoInventory.invoices.READ`
   - If Zoho rejects a scope name, record the exact error and the spelling Zoho accepts; never widen to FullAccess.
   - Time duration: the longest offered. Record the options shown.
   - Description: `Verzo test read-only`.
   - If an organization or portal selector appears, pick `Verzo Test` and record its label.
   - When the code is shown, follow hard rule 1 (grant code hand-over) immediately; it expires in minutes.
5. Do not create a "Server-based" or "Client-based" client. Do not revoke anything.

## Final report (copy into chat exactly in this format; no secrets)

```
VERZO ZOHO REPORT — <date>

ORG
- Sign-up path used + any card/sales step seen:
- Data centre (domain) + app URL:
- Organization name | Organization ID | where the UI shows the id:
- Country | base currency | time zone (exact labels and values):
- Plan now | trial end date:
- Plan screen: approvals on which plans | webhooks on which plans | custom functions on which plans | API calls/day per plan (exact text):
- Webhook screen on current plan (allowed / exact message):
- Locations (name | id), and the "enable locations" label/path:

TEST DATA (ids + exact status text as shown in list and detail)
- Vendors | customer | items (id, unit, reorder level) :
- Stock per item per location (as shown):
- PO triad: PO id | line ids if visible | status | receive id + status | bill id + status + created from (PO or receive):
- PO billed before receive: PO id | bill id | statuses:
- Draft PO id:
- Void bill id | status text:
- SO shipped not invoiced: SO id | package id | shipment id | statuses:
- SO invoiced: SO id | invoice id | statuses:

SELF CLIENT
- API Console URL used:
- Exact button/tab labels seen:
- Client ID:
- Client Secret: stored by user yes/no
- Scopes accepted (exact string) | any scope error (exact text):
- Code duration options shown | chosen:
- Org/portal selector shown (label/value):
- Refresh token exchange: done / failed (message, no secrets):

DEVIATIONS FROM THE INSTRUCTIONS (what the screen actually showed)
-

OPEN QUESTIONS / BLOCKERS
-
```
