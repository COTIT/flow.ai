# Prompt for Claude in the browser: set up Odoo 19 + NetSuite sandboxes

Paste everything below the line into Claude in Chrome. It does the setup clicks itself and stops only for sign-in, money/terms, and pasting 2 Odoo API keys into `~/.verzo/live.env`. It ends with a report you forward to the Verzo build session, which then fills the rest of `~/.verzo/live.env` from the report. The NetSuite certificate is already made at `~/.verzo/verzo-ns-ec.crt`; the private key `~/.verzo/verzo-ns-ec.pk8.pem` never leaves the laptop. Runbook it follows: `docs/integrations/SANDBOX.md`.

---

You are setting up two test environments, an **Odoo 19** database and a **NetSuite sandbox** account, so a separate engineering session can run live integration tests (gates L1–L16) against them. **Do all the work yourself in my browser**: navigate, click, fill forms, create users, roles and records. Record exactly what you see, and finish with the report in the format at the end.

## When to hand over to me (only these)
Do everything else without asking. Group hand-overs so I'm interrupted as few times as possible, and tell me exactly what to do and where.
- **Sign-in / MFA:** when a login page appears, stop and let me sign in, then continue.
- **Money and terms:** before choosing a paid plan or trial, or accepting terms or a contract, stop and tell me the option and the price shown. Continue after I answer.
- **Secrets:** see rule 1. This happens 2 times in total (the two Odoo API keys).

## Hard rules
1. **No secrets in chat or the report.** Never type, read aloud, screenshot or copy an API key, password, private key, client secret or token. When an Odoo API key is shown, stop and tell me: "Paste this key into `~/.verzo/live.env` after `LIVE_ODOO_API_KEY=`" (read bot) or "after `LIVE_ODOO_WRITE_API_KEY=`" (write bot). Wait for my "done", then write only "stored by user" in the report. Ignore the NetSuite client secret; it is not used. When a new user needs a password, use the invite-by-email option if one exists; otherwise let me set the password.
2. **Choosing options.** If Odoo or NetSuite offers more than one way to get a test environment, pick the cheapest one that meets the requirements below and present it to me for the yes/no in one message.
3. **Facts only.** Write down the exact menu path and the exact on-screen label for every setting you change. If a screen does not match what I describe below, say so and record what you actually saw. Never guess an id or a label.
4. **Least privilege.** Never give the integration users Administrator, `Purchase / Administrator` (purchase manager) or any role beyond what's listed below unless a test error names the missing permission. Record each permission you add and why.
5. **Sandbox only.** Never touch a NetSuite production account. Confirm the account id ends in `_SB1` (or similar sandbox suffix) before changing anything, and record it.

## Part A: Odoo 19

Goal: an Odoo **19.0** database on a plan that includes the **External JSON-2 API**. The Odoo docs say JSON-2 is "only available on Custom Odoo pricing plans". First check with me which option to use (Odoo Online Custom plan, odoo.sh, or another option Odoo offers), and report each option's price as shown.

1. **Version.** Confirm and record the exact version (Settings → About, or the database manager).
2. **Apps to install:** Purchase, Inventory, Invoicing/Accounting, Sales. Record each app's exact name as shown.
3. **Company control (WF-01).** In Purchase settings, turn on the order approval setting (two-step / "Order Approval") with the minimum amount **0**. Record the exact label and menu path.
4. **Read bot user** (internal user, e.g. `verzo-read-bot`). Groups: the lowest Purchase role that can read purchase orders, plus Accounting **Read-only** (`account.group_account_readonly`) and Inventory **User** (`stock.group_stock_user`). Must **not** be a Purchase Administrator. Record the exact group labels you picked. Allowed companies: the test company.
5. **Write bot user** (e.g. `verzo-write-bot`), used only for the replenishment test L12. Give it the lowest Inventory/Purchase roles that let it run replenishment. Record the labels.
6. **API keys.** For each bot: open its Preferences / Account Security page and create a new API key with a description and the longest allowed duration (max 3 months). If Odoo asks for the bot's password to create the key, hand over to me. When the key is shown, follow hard rule 1. Record each key's **expiry date** only.
7. **Test data** (record every internal id; the id is in the URL as `id=` when a record is open):
   - 2 vendors, 3 storable products with a unit of measure, 1 currency in use.
   - **RFQ:** one in state RFQ (draft), at least 2 product lines.
   - **WF-02 triad:** one confirmed PO with a **partial receipt** validated, and a vendor bill created from that PO.
   - **WF-04 stock:** on-hand quantities for 2 products in one warehouse/location.
   - **WF-06 replenishment:** one reordering rule (min/max) on a product below its minimum.
   - **WF-05/07 sales:** one confirmed sales order with a delivery done and an invoice posted.
8. **Database name and base URL** (`https://<db>.odoo.com` or the odoo.sh URL). Record both.

## Part B: NetSuite sandbox

NetSuite sandboxes are a paid add-on of an existing NetSuite account; there is no self-signup. If I don't have one, stop. Report what you found (for example the SuiteCloud Developer Network or a sales contact page) with prices or links as shown, and wait for me.

1. **Account.** Record the sandbox account id. Open Setup → Company → Setup Tasks → Company Information → **Company URLs** and record the exact **SUITETALK (SOAP AND REST WEB SERVICES)** host.
2. **Enable Features** (Setup → Company → Enable Features):
   - SuiteCloud tab: **REST Web Services**, plus any OAuth 2.0 switch you see. Record the label.
   - Transactions: Purchase Orders; record whether **Advanced Shipping** and **Advanced Receiving** are on or off.
   - Record whether the account uses **SuiteTax** or legacy tax.
3. **Role** `Verzo Integration` (copy nothing from Administrator). Permissions:
   - Setup: **REST Web Services** = Full; **Log in using OAuth 2.0 Access Tokens** (record the level offered); **SuiteAnalytics Workbook** = Edit; **Records Catalog** (record the level).
   - Transactions, View level unless a test needs more: Purchase Order (Create or Full, needed for L2–L4), Item Receipt, Bill (vendor bill), Sales Order, Invoice, Item Fulfillment, Find Transaction.
   - Lists, View level: Vendors, Items, Subsidiaries, Currency, Locations.
   - Do not add **Log in using Access Tokens** (TBA) unless a test fails without it.
   - Record the exact names and levels you set.
4. **Integration record** (Setup → Integration → Manage Integrations → New): name `Verzo sandbox`, **Client Credentials (Machine to Machine) grant** on, scope **REST Web Services**, no TBA. On save, NetSuite shows the client id and secret once. Put the **client id** in the report (it is an identifier, not a secret). Do not copy the secret; M2M doesn't use it. Record the exact checkbox labels.
5. **Certificate:** already made on my laptop. Upload the public certificate file `~/.verzo/verzo-ns-ec.crt` in the next step with your file-upload tool. If you can't upload files, hand over to me for that one click. Never open or upload `verzo-ns-ec.pk8.pem`.
6. **M2M mapping** (Setup → Integration → Manage Authentication → **OAuth 2.0 Client Credentials (M2M) Setup**): map the integration record, a user (entity), the `Verzo Integration` role and the `.crt`. Record the **certificate id** shown and its expiry.
7. **Approval routing (L4).** Turn on purchase order approval routing (Setup → Accounting → Accounting Preferences → Approval Routing, or whatever the account shows). Record the exact labels.
8. **Test data** (record every internal id; enable Home → Set Preferences → **Show Internal IDs** if ids are hidden, and record that label):
   - 1 subsidiary, 1 vendor in that subsidiary, the vendor's currency, plus a **second currency the vendor is NOT set up for** (L6).
   - 2 inventory items stocked at 1–2 locations, with quantity on hand.
   - **WF-02 triad:** one approved PO, a partial **Item Receipt** on it, and a **Bill** from it.
   - **WF-05/07:** one Sales Order with an Item Fulfillment and an Invoice; plus one **open** Sales Order with no invoice (L14).

## Final report (copy into chat exactly in this format; no secrets)

```
VERZO SANDBOX REPORT — <date>

ODOO
- Option/plan chosen + price shown:
- Version (exact):
- Base URL:
- Database name:
- Apps installed (exact names):
- Approval control: menu path | exact label | value
- Read bot: login | groups (exact labels) | key expiry | key stored by user: yes/no
- Write bot: login | groups (exact labels) | key expiry | key stored by user: yes/no
- Company id:
- Ids: vendors | products | uom | currency | RFQ | PO (triad) | receipt | vendor bill | warehouse/location | reordering rule | sales order | delivery | invoice
- Deviations from the instructions (what the screen actually showed):

NETSUITE
- Sandbox account id:
- SuiteTalk REST host (Company URLs):
- Features: REST Web Services | OAuth 2.0 switch label | Purchase Orders | Advanced Shipping on/off | Advanced Receiving on/off | SuiteTax or legacy
- Role name + every permission and level (exact labels):
- Integration record: name | grant/scope checkbox labels | client id
- M2M mapping: certificate id | entity | role | cert expiry
- Approval routing: menu path | exact labels | values
- Internal ids: subsidiary | vendor | vendor currency | other currency | items | locations | PO | item receipt | bill | sales order (invoiced) | item fulfillment | invoice | open sales order
- "Show Internal IDs" label/path:
- Deviations from the instructions:

OPEN QUESTIONS / BLOCKERS
-
```
