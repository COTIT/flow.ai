# Wave 2 evidence: multi-ERP pain points and API surface (2026-11-30)

Companion to [../WAVE2-PLAN.md](../WAVE2-PLAN.md). Research only; nothing here was built.

**How this was gathered.** Four research passes on 2026-11-30: finance across entities (rows `F-xx`), master data and controls (`M-xx`), operations across entities (`O-xx`), and an official-docs check of the API objects wave 2 would call (`A-Qn` tables). Each row cites a URL, a verbatim quote of 15 words or fewer, and a date.

**Limits, stated plainly.**
- Reddit refused automated search and fetch, so there are **no Reddit rows**. Oracle's NetSuite community timed out; those rows say **snippet only** (seen in search results, page not read in full).
- Source type labels: `forum` (user forum / product-ideas thread, first-hand), `consultancy` (advisor or implementer), `vendor` (sells a fix; weaker evidence), `vendor docs` (product documentation describing a limit), `trade press`, `primary filing`.
- Numbers appear only where a source states them, quoted with the row id. Vendor numbers are labelled vendor. Anything a researcher concluded without a source is marked **INFERENCE**.
- "single-ERP multi-co" rows describe several companies inside one ERP. They are kept because the same step fails even there; they are weaker evidence for the multi-ERP case.

**Row → workflow index** (wave-2 ids from WAVE2-PLAN §3):

| Workflow | Rows |
|---|---|
| WF-09 IC balance reconciliation | F-13, F-14, F-17, F-21, F-22, F-23, F-25, F-26, F-27, O-24, O-25, O-26, O-28 |
| WF-10 IC in-transit tracker | O-01, O-02, O-03, O-04, O-05, O-07, O-25 |
| WF-11 Customer view across ERPs | O-15, O-16, O-17, O-18, O-19, M-06 |
| WF-12 Group close pack | F-01, F-04, F-05, F-10, F-11, F-12, F-16, F-20, F-22, F-24, F-28, F-29, O-21, O-22, O-23 |
| WF-13 IC invoice → mirror bill | F-02, F-03, F-07, F-08, F-09, F-15, O-06, O-07 |
| WF-14 Group vendor dedupe + duplicate bills | M-01, M-02, M-03, M-04, M-05, M-24, M-26 |
| WF-15 Item onboarding to every ERP | M-07, M-08, M-09, M-10, M-11, M-12, M-25, O-20 |
| WF-16 IC order mirror | O-06, O-08, O-24, O-25, O-26, F-02 |
| WF-17 Group credit exposure | M-13, M-14, M-15, O-15 |
| WF-18 Vendor bank-change control | M-19, M-20, M-21 |
| WF-19 Access review across ERPs | M-22, M-23 |
| WF-20 Group AR: cross-entity cash + statement | F-03, O-15, M-06 |
| WF-21 FX rate consistency | F-06, F-13, F-14, F-18, F-19, F-24 |
| WF-22 Cross-ERP customer return | O-09, O-12, O-13, O-14 |
| Not ranked (evidence gap or out of scope) | O-10, O-11 (landed cost), O-27 (AP payment run), M-16, M-17, M-18 (price/UoM/tax, thin) |

---

# Part F — Finance across entities
### 1. Evidence table

| id | pain point (one line) | source type | URL | verbatim quote ≤15 words | date | ERPs named |
|---|---|---|---|---|---|---|
| F-01 | Group of 4 subsidiaries consolidates by exporting each Zoho org to Excel macros; IC eliminations and FX by hand | forum (feature request, Zoho Community; framed as a "real-world scenario") | https://help.zoho.com/portal/en/community/topic/automated-multi-subsidiary-consolidation-engine-in-zoho-books | "Manually identifies and eliminates inter-company transactions" | undated | Zoho Books |
| F-02 | Indian parent and Dubai subsidiary on separate Zoho Books orgs; sale in one does not create the purchase in the other; no group statements | forum (Zoho Community) | https://help.zoho.com/portal/en/community/topic/zoho-books-inter-company-integration?page=1 | "can the corresponding purchase entry be automatically created in the other entity" | undated, no reply shown | Zoho Books (2 orgs) |
| F-03 | Invoice issued by company B but paid into company A's bank; no clean way to reconcile and leave an IC balance | forum (Odoo, v15) | https://odoo.com/forum/help-1/how-would-i-reconcile-a-payment-recieved-in-the-bank-of-company-a-but-invoiced-from-company-b-278099 | "invoices are send by our secondary company (B) but paid on the first (A)" | undated (v15 tag); no accepted answer | Odoo |
| F-04 | Consolidation module removed; user cannot find how to post IC elimination journals (e.g. IC loans) | forum (Odoo, v19) | https://www.odoo.com/forum/help-1/consolidations-within-odoo-version-19-288028 | "did away with the Consolidation Module with version 18" | undated (v19, so 2025–26) | Odoo |
| F-05 | Consolidation CoA mapping removed; Swiss chart of 200 accounts vs German chart of 1,200; asks whether to create about 1,000 dummy accounts | forum (Odoo, v18) | https://www.odoo.com/forum/help-1/odoo18-new-consolidation-features-263785 | "Odoo requires each subsidiary to have the same list of accounts" (claim disputed in the best answer) | undated (v18) | Odoo |
| F-06 | Multi-company balance sheet in different currencies: translation rates don't match Odoo's own rate table; unresolved, possible bug | forum (Odoo) | https://www.odoo.com/hi_IN/forum/help-1/foreign-exchange-rate-conversion-of-current-year-unallocated-earnings-in-multi-currency-balance-sheet-reports-288399 | "the conversion exchange rates do not agree to those listed in Odoo" | Oct 2025 (date in quoted notification) | Odoo |
| F-07 | After an upgrade, mirror vendor bill from the IC customer invoice silently stops being created (company-specific setting) | forum (Odoo) | https://www.odoo.com/forum/help-1/automatic-intercompany-supplier-invoice-no-longer-generated-after-upgrading-from-odoo-13-odoo-16-282022 | "the supplier invoice is no longer automatically created" | undated (Odoo 13 to 16) | Odoo |
| F-08 | Every transaction keyed twice (entity plus consolidated company); no IC feature at the time; workaround is export/import | forum (ERPNext) | https://discuss.frappe.io/t/consolidation-of-two-companies-in-erpnext-but-ignore-inter-company-transactions/32874 | "Inter-company transaction feature is not available as of now." | 2018-01-18 (reply 2018-01-21) | ERPNext |
| F-09 | ERPNext's inter-company journal still needs the second side made by hand; user wants to record it once | forum (ERPNext) | https://discuss.frappe.io/t/intercompany-journal-entry/148335/3 | "this way I need to make the other entry manually, right?" | 2025-06-10 | ERPNext |
| F-10 | ERPNext consolidated report does not eliminate IC; elimination is a manual journal entry or done outside the ERP | vendor (official docs) | https://docs.frappe.io/erpnext/consolidated-financial-statements | "Sales, purchases, receivables and payables between group companies are not removed." | undated (current docs) | ERPNext |
| F-11 | Acquired subsidiary put on QuickBooks because the NetSuite edition could not add a subsidiary; now has to map its CoA to the parent's | forum (QuickBooks Community) | https://quickbooks.intuit.com/learn-support/en-us/reports-and-accounting/how-can-i-map-parent-company-s-chart-of-accounts-to-newly/00/1054728 | "Main ERP is basic NetSuite which did not allow subsidiary addition." | 2022-03-16 | NetSuite + QuickBooks Online |
| F-12 | Monthly consolidation in NetSuite while one subsidiary stays on another ERP's GL; poster proposes importing its full GL activity each month | forum (NetSuite Community) — **snippet only** | https://community.oracle.com/netsuite/english/discussion/4215399/consolidating-a-quot-non-netsuite-quot-subsidiary | "monthly consolidation in NetSuite when one subsidiary is using a different ERP general ledger system" | undated | NetSuite + unnamed other ERP |
| F-13 | Multi-currency subsidiaries: IC payable and receivable don't net to zero after elimination; about $3k gap for months | forum (NetSuite Community) — **snippet only** | https://community.oracle.com/Netsuite/english/discussion/4472684/intercompany-accounts-do-not-balance | "multiple subsidiaries with different levels and different currencies" | undated | NetSuite |
| F-14 | After re-running currency revaluation and IC elimination, a residual (625.93) stays on the IC payable | forum (NetSuite Community) — **snippet only** | https://community.oracle.com/netsuite/english/discussion/comment/16911241 | — (no verbatim quote captured; snippet paraphrase only) | 2025 (refers to reopening Jan 2025) | NetSuite |
| F-15 | IC journal in one org must be re-keyed in the linked org; vendor says it has no plans to mirror journals | forum (Xero Product Ideas) | https://productideas.xero.com/forums/967136-banking-chart-of-accounts/suggestions/51269635-intercompany-journal-mirroring | "This is time-consuming, error-prone, and breaks the audit trail across the group." | 2026-05-06 | Xero |
| F-16 | No group consolidation (idea open since 2012, 280 votes); users consolidate in Excel and download reports per org | forum (Xero Product Ideas) | https://productideas.xero.com/forums/967133-reports-tax/suggestions/44960413-reporting-ability-to-consolidate-multiple-xero-o | "its very time consuming to consolidate via excel" | idea 2012-10-23; comment 2026-05-19 | Xero |
| F-17 | Matching inter-entity loan transfers across separate orgs is manual (switching between org tabs) | forum (Xero Product Ideas) | https://productideas.xero.com/forums/939198-for-small-businesses/suggestions/44960587-reconciliation-inter-entity-loan-reconciliation | "would literally save Days of time" | idea 2013-09-18; comment 2024-03-07 | Xero |
| F-18 | Foreign-currency IC loans can only be revalued if disguised as bank accounts, which confuses auditors | forum (Xero Product Ideas) | https://productideas.xero.com/forums/967136-banking-chart-of-accounts/suggestions/51269656-intercompany-loan-accounts-fx-revaluation | "classify intercompany loan accounts as bank accounts, purely to get the FX conversion" | idea 2023-02-15; comment 2026-05-06 | Xero |
| F-19 | IC AR/AP between subsidiaries with different base currencies leaves a consolidated difference after revaluation | consultancy (RSM technology blog) | https://technologyblog.rsmus.com/netsuite/fx-intercompany-ar-ap-revaluation | "not denominating a single currency for an intercompany transaction" | 2022-06-27 | NetSuite |
| F-20 | 43 entities, each on its own QuickBooks, consolidated in a 25-tab spreadsheet | vendor (Sage blog, customer quotes) | https://www.sage.com/en-us/blog/using-quickbooks-to-managed-multiple-entities-dont/ | "exporting financials from QuickBooks to Excel for consolidation was an ongoing nightmare" | 2022-08-15 | QuickBooks (to Sage Intacct) |
| F-21 | IC settlement was a manual half-day job, run quarterly | vendor (same Sage blog, Blue River PetCare) | https://www.sage.com/en-us/blog/using-quickbooks-to-managed-multiple-entities-dont/ | "Intercompany used to be very manual" | 2022-08-15 | QuickBooks (to Sage Intacct) |
| F-22 | Acquisitive group's subdivisions run different ERP and POS systems; consolidated close relies on daily calls and standups | consultancy/press (Journal of Accountancy; quotes from TrueBlue staff) | https://www.journalofaccountancy.com/issues/2016/dec/intercompany-accounting-best-practices.html | "Disparate software systems are definitely a challenge," | 2016-12-01 | unnamed "different ERP and point-of-sale systems" |
| F-23 | PE holding company with 20 acquisitions on 20 accounting systems; IC mismatches sat in spreadsheets for months | consultancy/implementer (ContinuServe; own client story) | https://continuserve.com/2025/12/netsuite-multi-entity-consolidation-for-pe-portfolio-companies-your-questions-answered/ | "20 different accounting systems – including QuickBooks, MS Dynamics, JobBoss, Cyframe, Profitmaker, and Essent One" | Dec 2025 (from URL) | QuickBooks, MS Dynamics, JobBoss, Cyframe, Profitmaker, Essent One, then NetSuite |
| F-24 | After an acquisition, the acquiree sends trial balances from its local ledger, which get loaded by template; not detailed enough to match IC | consultancy (Deloitte) | https://www.deloitte.com/us/en/programs/center-for-controllership/blogs/intercompany-accounting-m-and-a-challenges.html | "usually export their trial balances from their local accounting systems" | undated | generic ("heterogeneous financial systems") |
| F-25 | Finding trading partners, settlement-eligible items and net positions is manual; slow reconciliation delays settlement | consultancy (Deloitte) | https://www.deloitte.com/us/en/programs/center-for-controllership/blogs/intercompany-accounting.html | "The manual nature of the reconciliation processes can significantly delay settlements" | 2024-11-14 | generic ("numerous source systems") |
| F-26 | Counterparties in different ERPs; disputes and recharges approved by controller-to-controller email | vendor (Trintech blog) | https://www.trintech.com/blog/intercompany-prevention-is-the-best-medicine/ | "an email approval from group controller in North America to group controller in the UK" | 2019-07-04 | generic ("different ERP systems… due to mergers and acquisitions") |
| F-27 | ERPs only partly solve IC; old unreconciled IC balances | vendor-sponsored survey (FourQ and Dimensional Research, via CPA Practice Advisor) | https://www.cpapracticeadvisor.com/2021/12/17/survey-shows-intercompany-issues-impacting-corporations-business-finance-and-accounting-operations/46842/ | "96% of respondents agree that ERP systems only partially solve intercompany challenges." | 2021-12-17 | generic |
| F-28 | Trial balance chased by hand from every entity each period; CoA mapping never finished; IC matching grows with each entity pair | vendor (Numeric blog) | https://www.numeric.io/blog/multi-entity-consolidation-guide | "Trial balance collection is manual every entity, every period, along with the chasing that implies." | 2026-09-02 | generic |
| F-29 | Multinationals keep each subsidiary's books in a different system and consolidate periodically at high cost | forum (Hacker News comment by cynusx) | https://hn.algolia.com/api/v1/search?query=consolidation%20subsidiaries%20ERP&tags=comment (objectID 24881404) | "Their accounting of every subsidiary is in a different system" | 2020-10-24 | none named |

### 2. Pain clusters: what people do by hand today

**A. Mirror entries: one IC deal keyed twice (F-02, F-07, F-08, F-09, F-15, F-03)**
- When the entities sit in separate instances (two Zoho orgs, two Xero orgs, separate ERPNext entries), the seller's invoice or journal has to be re-keyed as a bill or journal in the buyer's books (F-02, F-08, F-09, F-15).
- Even when the ERP can create the mirror bill automatically, a per-company setting is involved, and the mirror can silently stop being created after an upgrade (F-07).
- Cross-entity cash (B invoices, A gets paid) has no built-in clearing step, so the accountant posts a manual IC journal and works out the leftover IC balance (F-03).
- F-15 states the cost directly: time, errors and a broken audit trail.
- INFERENCE: across *different* ERPs (e.g. NetSuite parent + QuickBooks child, F-11) no native mirroring exists at all, so this becomes email plus re-keying by the receiving entity's bookkeeper.

**B. Due to / due from mismatches and settlement (F-13, F-14, F-17, F-21, F-25, F-26, F-27, F-23)**
- Each side reconciles its own IC account. Matching loan transfers across separate orgs means flipping between logins or tabs (F-17).
- Differences are settled by controller-to-controller email (F-26). The Trintech source also cites a Hackett Group 2017 figure: 64% list timely agreement with counterparties as one of the largest hold-ups (see section 3).
- Leftover differences remain after elimination runs and nobody can explain them (F-13, F-14). In the PE case, mismatches sat in spreadsheets for months (F-23).
- Settlement and netting are worked out by hand: trading partners, eligible items and net positions (F-25). In F-21, settlement was a manual half-day job done only quarterly.
- F-27 (vendor-sponsored survey) reports that 48% have unreconciled IC balances more than five years old.

**C. Consolidation and eliminations outside the ERP (F-01, F-04, F-10, F-16, F-20, F-22, F-24, F-28, F-29, F-12)**
- The usual routine: export each entity's trial balance or P&L/BS (F-01, F-16, F-24, F-28), paste into Excel workbooks with macros and many tabs (F-01; 25 tabs in F-20), post eliminations and consolidation adjustments in the spreadsheet (F-01, F-10), then reconcile the result back to each ledger (F-28).
- Group finance waits on every entity to send its trial balance and chases late ones (F-28). F-22 describes daily standups and calls to hold the close together.
- Even single-vendor setups leave eliminations manual: ERPNext docs (F-10); Odoo removed its consolidation module (F-04); Xero has no consolidation (F-16).
- A subsidiary that stays on another ERP gets loaded into the parent by monthly GL or trial-balance import (F-12, F-24).

**D. Chart-of-accounts mapping across systems (F-05, F-11, F-23, F-28, F-24)**
- An acquired entity keeps its own CoA (F-11, F-23, F-24). Someone builds a mapping to the parent CoA, in a spreadsheet or by importing a new CoA (F-11).
- The mapping breaks when an entity adds accounts (F-28: "that mapping is never finished").
- Charts differ in size across countries (Swiss 200 vs German 1,200 accounts). People consider dummy accounts or tags as workarounds (F-05).
- INFERENCE: mapping upkeep falls on group finance, and entity accountants are not told when a new account breaks the mapping.

**E. FX and multi-currency revaluation across entities (F-06, F-13, F-14, F-18, F-19, F-01, F-24)**
- Each entity revalues in its own base currency. If the two sides were booked in different currencies, revaluation leaves a consolidated difference (F-19), or a residual on the IC payable after elimination (F-14) or across several currencies (F-13).
- Translation at group level is done by hand in Excel (F-01) or does not match the ERP's rate table (F-06).
- Small ERPs cannot revalue non-bank IC loans, so people book them as fake bank accounts (F-18).
- Deloitte notes that FX rate differences cause variances in IC elimination and settlement (F-24).

**F. Audit trail across systems (F-15, F-26, F-23, F-22)**
- Approvals live in email (F-26). Re-keyed mirror entries break the link between the two sides (F-15). Matching evidence lives in spreadsheets (F-23).
- INFERENCE: auditors cannot follow one IC transaction from origin to elimination when its two halves sit in different ERPs, and nothing ties the email to the entries. No source here quantifies this.

### 3. Time-saving and error-rate numbers stated by sources (quoted, none invented)

- F-01 (Zoho Community feature request): "Reconciliation takes 5-7 days each quarter and is prone to errors"
- F-20 (Sage, vendor; Anchor Loans): 43 entities consolidated "in a spreadsheet with 25 tabs"; balance sheet reconciliation went from 12 business days to three (vendor-reported; fetch summary, not verbatim).
- F-21 (Sage, vendor; Blue River PetCare): "if everything goes smoothly it's a 30-minute process from start to finish" (it used to take more than half a day). Quarterly IC settlements became monthly and save up to seven hours (vendor-reported).
- F-20 page (Sage, vendor; Vets Pets): monthly close fell from as many as 23 days to as few as six (vendor-reported).
- F-23 (ContinuServe, implementer): "reduced from workday 19 to workday 10" — "a 9 day improvement" (own client story).
- F-17 (Xero forum comment): "would literally save Days of time" (no figure).
- F-22 (Journal of Accountancy, 2016, citing a Deloitte poll of more than 3,800 people): "disparate software systems in the different legal entities pose the biggest problem (21.4% of respondents)"
- F-26 (Trintech, vendor, citing Hackett Group 2017): "64% of companies that handle intercompany transactions list timely agreement with counterparties … as one of the largest hold-ups during their reconciliation process."
- F-27 (FourQ-sponsored survey): "96% of respondents agree that ERP systems only partially solve intercompany challenges." "Nearly half (48%) report unreconciled balances that are more than five years old." 90% said staff worked all-night shifts at least once a year because of IC issues (fetch summary, not verbatim).
- F-28 (Numeric, vendor): IC pairs grow combinatorially: 2 entities give 1 pair, 10 give 45, 20 give 190. Spreadsheet consolidation is "defensible" at roughly three to five entities.
- Snippet only, not opened (search-result summaries): SAPinsider 2023 says 55% of SAP customers call intercompany a "significant and growing challenge"; an SSON survey cited by BlackLine says about 60% spend two or more workdays a month on the IC close; Deloitte's survey says 54% process IC manually with limited counterparty visibility.

---

# Part M — Master data and controls
### 1. Evidence table

| id | pain point (one line) | source type | URL | verbatim quote (15 words or fewer) | date | ERPs named |
|---|---|---|---|---|---|---|
| M-01 | After a merger the same supplier sits in each legacy ERP under a different vendor code | vendor (AP automation blog) | https://kefron.com/finance-automation/news/invoice-processing-breaks-after-merger | "The same supplier exists in multiple versions across systems" | undated (page footer says 2026) | none named ("legacy system") |
| M-02 | Duplicate-invoice checks run per vendor record, so the same invoice can be paid twice | vendor (same article) | https://kefron.com/finance-automation/news/invoice-processing-breaks-after-merger | "will not catch a payment made twice under two different vendor records" | undated | none named |
| M-03 | Groups with several ERPs or acquisitions keep separate supplier records for the same vendor | vendor (Medius blog) | https://www.medius.com/blog/how-poor-supplier-data-leads-to-duplicate-payments/ | "often maintain separate supplier records for the same vendor" | 2026-07-22 | none named |
| M-04 | Duplicate vendor records share tax ID and bank account but have different IDs, so ID-keyed checks miss them | builder blog (dev.to, author sells a tool) | https://dev.to/onelifevibe/building-erpsav-vendor-master-duplicates-are-an-entity-resolution-problem-what-worked-what-broke-2jdn | "the same supplier entered the vendor master twice." | 2026-11-13 | ERPSav (author's own) |
| M-05 | Split vendor records cut rebates and spend reporting in half and leave credit notes unused | builder blog (same) | same as M-04 | "Volume rebates get calculated on half the true volume." | 2026-11-13 | ERPSav |
| M-06 | The same customer has a different ID in each ERP, so AR maps customers by hand | vendor (Peakflo blog) | https://peakflo.co/blog/multi-erp-invoice-delivery-automation-complexity | "the same customer has different IDs across each ERP" | 2026-05-25 | none named |
| M-07 | Three subsidiaries use three different part numbers for the same item | forum (NetSuite community), snippet only | https://community.oracle.com/Netsuite/english/discussion/comment/16914120 | "Company A may have COMPA-406-010, Company B has COMPB-406-010" | undated | NetSuite |
| M-08 | Two legal entities need two organizations but want one item master with no duplicate item data | forum (Zoho community), no replies | https://help.zoho.com/portal/en/community/topic/how-to-manage-two-gst-numbers-two-companies-in-a-single-zoho-inventory-organization | "Avoid maintaining duplicate item data" | undated | Zoho Inventory |
| M-09 | Zoho organizations cannot be linked, so each one keeps its own items | vendor docs, snippet only | https://www.zoho.com/inventory/help/settings/networking.html | "You cannot link organizations to each other." | undated | Zoho Inventory |
| M-10 | Two Odoo databases need the same products and stock kept in step in real time | forum (Odoo) | https://www.odoo.com/forum/help-1/how-to-sync-products-and-stocks-across-2-odoo-databases-hosted-on-same-server-277419 | "real-time synchronization of products and inventory between both databases" | undated | Odoo 16 |
| M-11 | Syncing products, categories and orders between two Odoo instances; the only answers are vendor pitches | forum (Odoo) | https://www.odoo.com/forum/help-1/connect-two-odoo-instances-190199 | "We are looking to synchronize two Odoo 14 instances." | undated | Odoo 14 |
| M-12 | Syncing data between two ERPNext instances needs database replication, which is described as heavy work | forum (Frappe discuss) | https://discuss.frappe.io/t/two-different-erpnext-instance-synch-data/33745 | "quite a process to undertake" | 2018-02-10 | ERPNext |
| M-13 | A customer that buys from two group companies cannot have one combined credit limit | forum (Frappe discuss) | https://discuss.frappe.io/t/company-group-wise-credit-limit-for-customer/97991 | "No way to set the group by the company with customers." | 2022-12-01 | ERPNext |
| M-14 | Credit limits need to vary by company, and the group also wants control over total exposure | forum (Frappe discuss) | https://discuss.frappe.io/t/credit-limit-of-customer-per-company/50580 | "The credit limit may vary for a customer for different companies of yours" | 2019-07-10 | ERPNext |
| M-15 | NetSuite's shared customer across subsidiaries does not support a credit limit per subsidiary | vendor docs | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_1509460470.html | "Credit Limit per Subsidiary" (listed as unsupported) | undated | NetSuite |
| M-16 | Price-list updates are recalculated outside the ERP and re-imported by hand each time | forum (NetSuite community), snippet only | https://community.oracle.com/netsuite/english/discussion/4481440/what-is-your-process-in-automatically-updating-price-lists | "go through this very manual price update process every time" | undated | NetSuite |
| M-17 | In intercompany stock transfers the order unit must equal the price unit, or the invoice will not post | vendor docs (SAP KBA 3649078), snippet only | https://userapps.support.sap.com/sap/support/knowledge/en/3649078 | "order unit of the item must be the same as the price unit" | undated | SAP ERP / S/4HANA |
| M-18 | A tax agency cannot be shared across subsidiaries, so tax setup is repeated per entity | forum (NetSuite community), snippet only | https://community.oracle.com/Netsuite/english/discussion/4493329/tax-agency-for-different-subsidiaries | "A tax agency can have only one subsidiary" | undated | NetSuite |
| M-19 | Impersonation at a Hong Kong subsidiary moved $46.7M; controls were found ineffective | primary filing (SEC 8-K) | https://www.sec.gov/Archives/edgar/data/1511737/000157104915006288/t1501817_8k.htm | "employee impersonation and fraudulent requests from an outside entity" | 2015-08-06 | none named |
| M-20 | A European subsidiary paid more than $37M on fraudulent payment directions | news (BleepingComputer) | https://www.bleepingcomputer.com/news/security/over-37-million-lost-by-toyota-boshoku-subsidiary-in-bec-scam/ | "fraudulent payment directions from a malicious third party" | 2019-09-06 | none named |
| M-21 | Treasury peers check supplier bank changes by callback or email; suppliers rarely reply to the emails | practitioner peer group (NeuGroup) | https://connect.neugroup.com/public/blogs/talking-shop-validating-changes-in-supplier-banking-details | "In practice, we typically don't see many responses to these mails." | 2024-05-29 | "multiple ERPs" (unnamed) |
| M-22 | Acquisitions grew in-scope systems to 20, with different user IDs per system for the same person | consultancy case (Protiviti) | https://tcblog.protiviti.com/2024/06/04/client-story-mastering-compliance-and-efficiency-with-sap-grc-access-and-process-control/ | "different user IDs for the same user within different SAP systems" | 2024-06-04 | SAP (many landscapes) |
| M-23 | Segregation-of-duties reviews that look at one ERP at a time miss conflicts across systems | audit firm (BDO) | https://www.bdo.com/insights/assurance/modernizing-segregation-of-duties-implications-for-internal-audit-leaders | "often centered on conflicts within a single ERP platform." | 2026-06-19 | none named |
| M-24 | Running several ERPs undermines a shared service centre; benchmark shows up to four or more | analyst (APQC via CFO.com) | https://cfo.com/news/too-many-erp-systems-are-a-bad-thing-metric-of-the-month/654844/ | "a complex systems environment with multiple ERPs will undermine the reason" | 2022-11-02 | none named |
| M-25 | Setting up a new SKU in local systems and SAP took weeks | consultancy case (Cognizant) | https://www.cognizant.com/ch/en/case-studies/manufacturing-sku-process-optimization | "two to twelve weeks" | undated | SAP + local systems |
| M-26 | At large firms integration problems come from running several ERPs picked up through acquisitions | forum (Hacker News comment 8311686) | https://news.ycombinator.com/item?id=8311686 | "running multiple ERPs they picked up through acquisition" | 2014-09-13 | SAP-class (general) |

Not used as rows, but they point the same way: an Odoo forum question on giving new customers the same pricelist in three companies (https://www.odoo.com/forum/help-1/how-to-assign-a-specific-default-pricelist-for-a-company-in-a-multicompany-environment-218708, question only), and a Frappe thread where a user restricted to one company cannot read other companies' credit limits (https://discuss.frappe.io/t/restricted-user-to-specific-company-cant-create-selling-document-when-credit-limit-is-populated-for-all-companies/55921, snippet only).

### 2. Recurring clusters: the manual steps people describe

#### C1. Duplicate vendor masters across ERPs, leading to duplicate payments (M-01 to M-05, M-24, M-26)
- After an acquisition each legacy ERP keeps its own vendor codes, so one supplier exists 2 to N times (M-01, M-03, M-26).
- Duplicate-invoice checks are keyed on vendor ID inside one system, so the same invoice entered under two vendor records passes both checks (M-02, M-04).
- Cleanup today means exporting vendor lists and matching them by tax ID, bank account and name outside the ERP. Kefron and the Stampli search snippet both describe this. Freezing the duplicate rather than deleting it is advised (M-04 search notes).
- Side effects: spend reports split, rebates come out short, credit notes sit unused on the "other" record (M-05).
- INFERENCE: AP in each entity enters vendors on its own. Nobody owns a group vendor list, so duplicates only surface when a supplier statement or an audit finds them.

#### C2. Customer master and credit exposure across entities (M-06, M-13, M-14, M-15)
- The same customer has a different ID in each ERP. AR analysts keep spreadsheet lookups to map them (M-06, vendor source).
- ERPNext and NetSuite cannot natively enforce one credit limit across group companies. The workaround is to split the limit by company, for example half each (M-13), or to keep a custom per-subsidiary field (NetSuite community, snippet only).
- Groups also want visibility of total exposure to a customer across companies, which the ERPs do not give (M-14).
- INFERENCE: when the entities run different ERPs (not one ERPNext or NetSuite instance), no system sees combined exposure. A credit hold in entity A does not stop entity B from shipping unless someone emails or checks a sheet.

#### C3. Item/SKU master duplication and onboarding into several systems (M-07 to M-12, M-25)
- Each subsidiary or instance gets its own part numbers for the same physical item (M-07).
- Zoho organizations cannot be linked, and users ask for a "common Item Master" with no answer (M-08, M-09).
- Odoo-to-Odoo and ERPNext-to-ERPNext sync is not native. Answers point to custom XML-RPC scripts, database replication or paid modules (M-10, M-11, M-12).
- SKU setup into local systems plus SAP took "two to twelve weeks" before automation (M-25).
- INFERENCE: a new product is keyed separately into each ERP by each entity's staff, usually from a shared spreadsheet or email. Codes, UoM and tax fields drift because each person fills them in separately.

#### C4. Price, UoM and tax-code propagation (M-16, M-17, M-18), thin evidence
- Prices are recalculated in a spreadsheet and re-imported into the ERP every time (M-16, snippet only). No source showed a native way to push one price change into a different ERP.
- UoM must line up across intercompany orders or the invoice fails (M-17). Tax setup is per subsidiary in NetSuite (M-18).
- INFERENCE: for side-by-side ERPs this repeats once per system, with a mapping table kept by hand.

#### C5. Vendor bank-detail changes and payment fraud at subsidiaries (M-19, M-20, M-21)
- Two documented cases where a subsidiary's finance team paid on fraudulent instructions: Ubiquiti's Hong Kong subsidiary, $46.7M, and Toyota Boshoku's European subsidiary, more than $37M (M-19, M-20).
- Peer practice for a bank change: callback to a contact already on file, or an ERP-triggered email to the supplier. Suppliers rarely answer the emails, and internal audit prefers callbacks (M-21).
- One peer runs a supplier self-service portal with dual approval that feeds the vendor master in multiple ERPs (M-21).
- INFERENCE: with several ERPs, a bank change verified in entity A is not reflected in entity B's vendor record. The same fraudulent request can be tried against each entity separately.

#### C6. User access and segregation of duties across many ERPs (M-22, M-23)
- Acquisitions multiply the in-scope systems (one case went "from four to 20 SAP landscapes"), and the same person has different user IDs in each (M-22).
- Segregation-of-duties reviews scoped to one ERP miss conflicts across systems (M-23).
- INFERENCE: joiner, mover and leaver changes are applied system by system from an HR list. Accounts the central directory does not cover (separate ERPs at subsidiaries) are the ones left active.

### 3. Numbers stated by sources (quoted, none invented)

| row | number | note |
|---|---|---|
| M-19 | "transfers of funds aggregating $46.7 million" | SEC 8-K, Hong Kong subsidiary |
| M-20 | about 4 billion yen, which the article converts to $37,472,000 | BleepingComputer, citing the company's statement |
| M-24 | 25th percentile and median: two ERPs; 75th percentile: "four or more" | APQC data, paraphrased by the fetch tool. Only the SSC quote in the table is verbatim |
| M-25 | before: "two to twelve weeks"; after: "one to two days to load precise SKU data automatically into local and SAP systems"; "8X faster" | Cognizant case study (consultancy, sells the fix) |
| M-22 | "from four to 20 SAP landscapes"; "Connecting 20 target systems from three different subsidiaries/acquisitions" | Protiviti case study |
| M-06 | "AR teams spend 2-5 hours weekly mapping customer data across systems"; "5-15 minutes per invoice to verify correct customer mapping" | vendor (Peakflo); no method given |
| M-01 | "50%+" of vendor master records inactive at the average organization | Kefron citing IOFM benchmarking |
| M-21 | "80% of organizations were victims of payments fraud attacks and attempts in 2023" | NeuGroup citing the AFP report |
| (search snippet, vendor) | Apex Analytix: "nearly 30 percent of the duplicate payments" its recovery audits find are triggered by vendor master errors | snippet only; the page would not load (header overflow) |

No source gave a measured error rate for multi-ERP item, price, UoM or tax mapping.

---

# Part O — Operations across entities
How the sources were checked:
- "opened" means the page was fetched and read. "snippet only" means only the search-result text was seen, because the page timed out, returned 404, or was login-walled.
- Reddit could not be fetched (the tool is blocked from reddit.com), and site-filtered searches returned no Reddit threads. Community evidence therefore comes from the Oracle NetSuite community, netsuiteprofessionals.com, the Odoo forum, discuss.frappe.io, the Zoho community, the Shopify community and Hacker News.
- Source type labels: forum = practitioner forum, consultancy = consultancy or practitioner blog, vendor = software-vendor marketing or case study, vendor-doc = official product documentation, trade press = professional journal.
- Several forum rows (O-08..O-11) describe several companies inside **one** ERP (multi-company Odoo or NetSuite OneWorld). They are kept because they show the same steps failing even inside one product. They are flagged "single-ERP multi-co".

### 1. Evidence table

| id | pain point (one line) | source type | URL | verbatim quote ≤15 words | date | ERPs named |
|---|---|---|---|---|---|---|
| O-01 | Stock shipped from a Navision unit into a NetSuite unit. A transfer order is impossible, so the options are CSV export/import, a manual adjustment or a custom integration. In-transit stock cannot be tracked. | forum (netsuiteprofessionals) — opened | https://netsuiteprofessionals.com/blog/question/help-with-stock-transfers-two-erps/ | "I do not see how you can perform a transfer order." | 2023-01-24/25 | NetSuite, Microsoft Navision |
| O-02 | Intercompany in-transit stock sits in the shipper's in-transit account, not the receiver's. NetSuite said inbound shipments don't support intercompany orders. | forum (Oracle NetSuite community) — snippet only | https://community.oracle.com/netsuite/english/discussion/comment/16847892 | "this inventory should not be in Subsidiary A's in-transit account" | undated | NetSuite (single-ERP multi-co) |
| O-03 | The intercompany receipt is rejected even though fulfilment and receipt quantities match. Cause: lot items, with the receipt dated later than the fulfilment. Still open across threads. | forum (Oracle NetSuite community) — snippet only | https://community.oracle.com/netsuite/english/discussion/4487894/you-cannot-receive-more-items-than-you-shipped-for-an-intercompany-transfer-order | "you cannot receive more items than you shipped for an intercompany transfer order" | 2023; repeat thread Jan 2026 (per search) | NetSuite (single-ERP multi-co) |
| O-04 | There is no inter-company stock transfer between sister companies. People were told to use a full sales→purchase cycle, or to hack out the warehouse-company check. The gap was open 2015→2020. | forum (discuss.frappe.io) — opened | https://discuss.frappe.io/t/transfer-material-from-one-company-to-another/8350 | "It's been nearly 4 years and nothing has been said about inter-company stock transfer." | 2015-11-10 → 2020-01-27 | ERPNext |
| O-05 | The inter-company workaround is an invoice pair (a sales invoice, then "Make Purchase Invoice"). It is blocked when the two companies' currencies differ; the fix is a manual multi-currency journal entry. | forum (discuss.frappe.io) — opened | https://discuss.frappe.io/t/inter-company-stock-transfer/60046 | "The Stock Transfer tool is coming soon." | 2020-04-06 → 2022-02-28 | ERPNext |
| O-06 | An Indian parent and a Dubai subsidiary sit in separate Zoho Books orgs. They ask whether a sale in one can auto-create the matching purchase in the other. No replies. | forum (Zoho community) — opened | https://help.zoho.com/portal/en/community/topic/zoho-books-inter-company-integration | "I wanted to know if this functionality is available in Zoho Books" | undated | Zoho Books |
| O-07 | Zoho says data cannot move automatically between two organizations; it must be exported from one and imported into the other. | vendor-doc — snippet only | https://www.zoho.com/en-sg/invoice/kb/general/import-export-invoice-org.md | "not possible to automatically transfer data between two organizations" | undated | Zoho Invoice |
| O-08 | Intercompany SO→PO mirroring works in one direction only. PO→SO fails with a route error, and the poster could not fix it after following the accepted answer. | forum (Odoo) — opened | https://www.odoo.com/forum/help-1/intercompany-auto-purchase-order-problem-259955 | "The routes are same for both companies, one is working other not." | undated (~2024) | Odoo Online (single-ERP multi-co) |
| O-09 | A customer return in company A does not create the mirrored return in company B. Credit notes can sync, but the stock return needs manual work or custom code. | forum (Odoo) — opened | https://www.odoo.com/forum/help-1/odoo-18-enterprise-inter-company-transaction-synchronization-returns-not-syncing-291969 | "Returns are not synchronized by design in Odoo 18 Inter-Company Transactions." | undated (Odoo 18 era) | Odoo 18 Enterprise (single-ERP multi-co) |
| O-10 | Freight on a warehouse-to-warehouse transfer cannot be allocated as landed cost. A fake transit "customer" location loses the cost adjustment on the next move. | forum (Odoo) — opened | https://odoo.com/forum/help-1/landed-cost-for-transit-warehouse-217495 | "You don't use internal transfer between warehouses." | undated | Odoo |
| O-11 | Landed cost on transfers: one allocation method per receipt (freight by qty, duty by value). Adding duty to a UK→US transfer receipt errors. Freight bills can arrive after the stock has moved on. | forum (Oracle NetSuite community) — snippet only; the exact comment URL for each snippet is not verified | https://community.oracle.com/netsuite/english/discussion/4509248/what-is-the-best-practice-for-entering-landed-cost-distributed-over-several-pos | "NetSuite only allows you to use one Cost Allocation Method per receipt" | undated | NetSuite |
| O-12 | Returns made in Shopify create no credit note and no restock in the separate inventory system, so staff redo every return by hand. Support had not fixed it after more than 2 months. | forum (Shopify community) — opened | https://community.shopify.com/t/facing-return-issues-with-cin7-core-and-online-store-any-solutions/315740 | "there is no solution right now aside from manually doing it." | 2024-04-19 → 2024-08-27 | Shopify, Cin7 Core (DEAR) |
| O-13 | Refund money and returned stock live in different systems. Both the ERP connector and the returns app can restock (double count). Refunds must be matched to the right invoice. | consultancy — opened | https://wavect.io/blog/shopify-erp-returns-refunds-integration.md | "Letting both the ERP connector and a returns application increase stock" | 2026-09-29 (upd. 2026-11-11) | Shopify, NetSuite, Celigo, Business Central |
| O-14 | Intercompany drop-ship returns are not supported. The workaround is a standalone RMA plus a separate intercompany transfer order, and the selling subsidiary cannot start the return with a credit memo. | vendor-doc — opened | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_N1493277.html | "NetSuite doesn't support returns for intercompany drop-ship orders." | undated (current help) | NetSuite |
| O-15 | Multi-entity AR: one customer has three account records in three ERPs, which causes duplicate dunning and mixed terms. Customers pay the wrong subsidiary's bank. Aging is exported from several systems each morning. | vendor — opened | https://www.stuut.ai/blog/multi-entity-order-to-cash-for-logistics-and-3pl-networks | "three separate account records in three different ERPs" | 2026-08-14 | SAP, Oracle, NetSuite, Dynamics |
| O-16 | Customer service in one subsidiary can't see orders from the others. Buyers reconcile a separate invoice stream per subsidiary. | vendor — opened | https://www.mirakl.com/blogs/b2b/the-challenges-of-multi-entity-b2b-organizations-why-key-customers-struggle/ | "Customer service teams within one subsidiary can't see purchase history from other divisions." | 2025-11-25 | none named |
| O-17 | Acquisitive distributors: service teams chase data across systems, stock decisions stay local, and consolidated reporting is reconciled by hand. | vendor — opened | https://www.infor.com/blog/erp-strategy-for-distributors | "service teams struggle to access information spread across multiple systems" | 2026-08-19 | none named |
| O-18 | Acquired branches run Eagle, DDI and Eclipse. Staff switch between ERPs to review customer and sales history, and the weekly buying review "took hours". | vendor case study — opened | https://www.phocassoftware.com/resources/case-studies/trade-supply-group | "took hours" | undated | Eagle, DDI, Eclipse (Epicor) |
| O-19 | Before consolidating more than 80 systems, service reps could see only their own orders and customers got several invoices. | vendor case study — snippet only (page 404) | https://global.hitachi-solutions.com/customer-stories/manufacturer-and-distributor/ | "Customer service representatives were only able to view their own individual orders." | undated | not named in snippet |
| O-20 | After M&A, the same product or vendor has different IDs in each ERP. Both legacy companies keep separate links to the same retailer. Data is reconciled by hand. | vendor (SPS Commerce) — opened | https://www.spscommerce.com/community/articles/what-is-erp-integration-debt-a-guide-for-post-manda-supply-chain-teams | "Teams reconcile information manually between ERP environments." | 2026-09-11 | none named |
| O-21 | During the 12–24 month post-acquisition window the acquired unit keeps its own ERP. Result: no intercompany automation, no master-data alignment, and reports rebuilt by hand. | consultancy (dev.to) — opened | https://dev.to/sapotacorp/post-acquisition-d365-onboarding-interim-connectors-first-33l0 | "Finance teams end up rebuilding everything manually for quarterly reports." | 2026-05-24 (year inferred from profile) | Dynamics 365 F&O; acquired ERP unnamed |
| O-22 | An acquired subsidiary was left on QuickBooks under a NetSuite parent. Each month its trial balance was exported and re-mapped by hand. | consultancy — opened | https://www.n-frames.com/quickbooks/vs-netsuite/ | "Every month someone exported its trial balance by hand and reformatted it" | undated (© 2026) | QuickBooks Online, NetSuite |
| O-23 | A third acquired subsidiary on separate books roughly doubled the close and left intercompany items uneliminated. | consultancy — opened | https://cfoproanalytics.com/cfo-wiki/fractional-cfo/quickbooks-to-netsuite-when-to-upgrade-your-accounting-system-and-when-not-to/ | "Their monthly close time went from 8 days to 17 days" | undated | QuickBooks (per-entity files) |
| O-24 | Intercompany across disparate systems: a consolidated view is hard to assemble, and reconciliation and elimination are slow. Deloitte poll: disparate systems ranked as the #1 intercompany challenge. | trade press (Journal of Accountancy) — opened | https://www.journalofaccountancy.com/issues/2016/dec/intercompany-accounting-best-practices.html | "Disparate software systems are definitely a challenge." | 2016-12-01 | none named |
| O-25 | Cut-off times differ between ERPs, and buyer and seller entities can't see each other's books. Wrong item or quantity forces whole invoices to be rejected, or checked in spreadsheets. | consultancy (EY) — opened | https://www.ey.com/en_us/alliances/how-to-drive-efficient-and-future-focused-intercompany-accounting | "The buyer and the seller can't see what's on each other's books." | 2021-02-23 | "different ERP systems" (unnamed) |
| O-26 | Manual work to find trading partners, eligible items and net positions delays intercompany settlement. Approvals happen over manual communication. | consultancy (Deloitte) — opened | https://www.deloitte.com/us/en/programs/center-for-controllership/blogs/intercompany-accounting.html | "The manual nature of the reconciliation processes can significantly delay settlements" | 2024-11-14 | ERP systems (unnamed) |
| O-27 | A central AP team pays 6 legal entities, each with its own bank. The payment run allows only one disbursement bank account. | forum (Oracle Customer Connect) — snippet only (login wall) | https://community.oracle.com/customerconnect/discussion/486041/payment-run-for-multipe-legal-entities | "The disbursement bank account field allows only one bank account in the PPR." | undated | Oracle Fusion (single-ERP multi-entity) |
| O-28 | Practitioner after an acquisition: intercompany is chronically messy. | forum (Hacker News comment 7858993) — opened via HN API | https://news.ycombinator.com/item?id=7858993 | "Intercompany stuff is also always a mess." | 2014-06-06 | none named |

Count: 28 rows. Strongest first-hand cross-ERP rows: O-01, O-12, O-22, O-23, O-06; O-04/O-05 for ERPNext.

### 2. Recurring pain clusters and today's manual steps

#### A. Intercompany stock transfers across entities and ERPs (O-01, O-02, O-03, O-04, O-05, O-06, O-07)
- Shipping and receiving entities each post their own half. NetSuite→Navision has no shared document, so people export a CSV from one ERP, import it or post an inventory adjustment in the other, or commission a custom integration (O-01). Zoho's own docs point to export→import between orgs (O-07).
- In-transit stock is the blind spot. Users want to see goods "on the truck" between entities but cannot (O-01). Even inside one ERP the in-transit balance lands on the wrong entity (O-02), or the receipt is rejected when dates or lots differ (O-03).
- ERPNext users were told to run a full sales→purchase invoice pair instead of a transfer, and the gap stayed open for years (O-04, O-05). A currency mismatch adds a manual journal entry (O-05).
- INFERENCE: the receiving warehouse waits for a shipping notice by email or spreadsheet before it can book the receipt, and finance reconciles the in-transit difference at month end.

#### B. Intercompany PO ↔ SO mirroring (O-06, O-08, O-24, O-25, O-26)
- Where no native pairing exists (separate Zoho orgs, different ERPs), the buying entity's PO is re-keyed as the seller's SO and invoice (O-06; EY on separate AR/AP handling, O-25).
- Even native one-ERP mirroring breaks one way and users cannot diagnose it (O-08).
- Mismatched item or quantity on one side means invoices get rejected or checked line by line in spreadsheets (O-25). Settlement and netting are worked out by hand, with approvals over email (O-26).
- Disparate systems are the most-cited intercompany problem in a large 2016 poll (O-24).

#### C. Returns / RMA / credit notes when the sale and the stock live in different systems (O-09, O-12, O-13, O-14)
- A return is entered in the selling system (Shopify, Odoo company A) and then re-entered as a credit note plus a restock in the inventory system (Cin7, Odoo company B). Thread consensus is "manually doing it" (O-12, O-09).
- Risks named: double restock when both the connector and the returns app add stock, a refund applied to the wrong invoice, and refund money confused with physical receipt (O-13).
- NetSuite intercompany drop-ship returns need two documents created by hand: a standalone RMA and a transfer order (O-14).
- INFERENCE: customer service waits for the warehouse to confirm receipt before finance issues the credit, and this hand-off crosses system boundaries.

#### D. Customer-service lookups and AR/collections across entities (O-15, O-16, O-17, O-18, O-19)
- Reps can see only their own entity's orders (O-16, O-19). To answer "what did we ship or invoice" they switch between ERPs or ask colleagues (O-17, O-18).
- The same customer exists as separate records in each ERP, so collections send duplicate dunning letters on mismatched terms (O-15). Aging is exported from each ERP every morning and merged, so it is "hours old" (O-15).
- Customers pay the wrong entity's bank account, and the cash is moved across entities by hand (O-15). Buyers get one invoice stream per subsidiary (O-16, O-19).
- No source showed a hand-built consolidated customer statement. INFERENCE: it is assembled in a spreadsheet from each ERP's open items.

#### E. Post-acquisition "run both ERPs" period and close (O-20, O-21, O-22, O-23, O-24, O-28)
- The acquired unit keeps its ERP for 12–24 months (O-21). Its trial balance is exported and re-mapped to the parent chart of accounts each month (O-22). Quarterly reports are rebuilt by hand (O-21).
- Item and vendor IDs differ between the two ERPs, and both companies keep separate links to the same trading partner (O-20).
- The close lengthens and intercompany items slip through eliminations (O-23).

#### F. Landed cost / freight across entities (O-10, O-11)
- Transfer freight and duty cannot be loaded onto inter-warehouse or intercompany moves natively. Users build fake transit locations or delivery+receipt pairs (O-10), or hit one-method-per-receipt limits and allocation errors (O-11).
- Freight bills arrive after the stock has already moved on, so the cost cannot be pushed onto it (O-11, snippet).

#### G. Period-end cut-off and valuation (O-02, O-03, O-25)
- Each ERP cuts off at a different time, and EY reports AR cut off one workday and AP a day later (O-25). Goods shipped but not received straddle the period (O-02, O-03).
- INFERENCE: controllers list open in-transit items by hand each month end.

#### H. AP payment runs across entities (O-27)
- Only weak evidence was found: one login-walled thread (single ERP, multiple entities) where one payment run cannot use several entity bank accounts. Vendor content (Corpay) exists, but it is marketing and is not tabled. **Gap.**

#### I. Cycle counts posted to several systems
- No first-hand source found, only WMS vendor docs on deferred and immediate posting. **Gap**: do not claim it as a researched pain.

### 3. Numbers stated by sources (quoted; none invented)

- O-23: "Their monthly close time went from 8 days to 17 days"; "$140,000 in intercompany transactions that weren't eliminated properly".
- O-24: Deloitte 2016 poll of more than 3,800 professionals. Disparate software systems ranked first at **21.4%**, intercompany settlement second at **16.8%**. Only **9.2%** said an intercompany framework was in place. Webcast poll, not validated by Deloitte.
- Search snippet, related to O-24 (not opened): Deloitte 2022 poll of more than 3,900 respondents. "nearly one-quarter (24.4%)" named technology, including disparate systems, as the greatest intercompany challenge.
- O-18: 20–30% faster reporting, and 20–30% less time reviewing customer sales history once staff no longer switched ERPs. Vendor case study.
- O-15: typical AR teams spend "60 to 70%" of their time on payment matching, invoice resends and routine follow-ups. Vendor, no study cited.
- O-21: phased migration over 12–24 months; the migration plan typically ships 12–18 months after the acquisition.
- O-19: more than 80 systems consolidated to one (snippet only).
- O-12: support did not fix the problem in "over two months" (forum).
- O-16: backend ERP consolidation can take 2–5 years (vendor).

---

# Part A — Official API surface check (docs and source only)
Checked 2026-11-30. Sources: official vendor docs or official source only.
- Odoo: github.com/odoo/odoo branch `19.0` (Community source) + github.com/odoo/documentation branch `19.0`. Enterprise code is private, so "Enterprise-only" means the module is **absent from Community** and the Community settings field uses `widget="upgrade_boolean"` (the Enterprise upsell toggle).
- NetSuite: docs.oracle.com NetSuite help + SuiteScript Records Browser 2026.1 (system.netsuite.com). The REST API Browser index could not be fetched (returned "Page Not Found" to curl), so field-level REST metadata (`x-ns-filterable`) is not verified.
- Zoho: zoho.com/inventory/api/v1 pages (downloaded and parsed). Where Inventory lacks something, the Zoho Books v3 equivalent is noted.
- ERPNext/Frappe: doctype JSON in github.com/frappe/erpnext `version-15` (spot-checked on `version-16`) and github.com/frappe/frappe `version-15`, plus docs.frappe.io.

Cross-cutting API access facts:
| platform | fact | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | JSON-2 external API | VERIFIED doc | https://github.com/odoo/documentation/blob/19.0/content/developer/reference/external_api.rst | "Post a JSON object at the ``/json/2/<model>/<method>`` URL." | Any public model method (search_read, create, write…) callable. |
| Odoo 19 | Plan restriction | VERIFIED doc | same | "Access to data via the external API is only available on *Custom* Odoo pricing plans." | Not on One App Free / Standard (Odoo Online). Self-hosted not affected. |
| Odoo 19 | XML-RPC/JSON-RPC deprecated | VERIFIED doc | same | "scheduled for removal in Odoo 22 (fall 2028) / Odoo Online 21.1 (winter 2027)" | Build on /json/2. |
| Odoo 19 | `write_date` on every model (modified-since) | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/odoo/orm/models.py | "LOG_ACCESS_COLUMNS = ['create_uid', 'create_date', 'write_uid', 'write_date']" | Filter `[('write_date','>',ts)]` via search_read. |
| NetSuite | REST collection filter `q` | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_1545222128.html | "filter the collection of all record instances by using the q query parameter" | Date ops AFTER/ON_OR_AFTER etc. Only `dateCreated` example shown; per-field filterability via metadata NOT verified. |
| NetSuite | SuiteQL over REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_157909186990.html | "Using SuiteQL queries, you can return a maximum of 100,000 results." | POST /services/rest/query/v1/suiteql. |
| Zoho Inv. | List endpoints have no modified-since filter | VERIFIED doc (absence) | https://www.zoho.com/inventory/api/v1/contacts/ | "Allowed Values: contact_name, first_name, last_name, email, outstanding_receivable_amount, created_time and last_modified_time" | That is `sort_column` only. Invoices sort lacks last_modified_time. Delta sync = sort + page scan. |
| ERPNext | REST list with filters / create | VERIFIED doc | https://docs.frappe.io/framework/user/en/api/rest | "Create a new document by sending a POST request to /api/resource/:doctype." | Filter example `filters=[["field2", ">", "value2"]]`; every doctype has standard `modified` field. |

### A-Q1. Customer and vendor/supplier masters

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `res.partner` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/odoo/addons/base/models/res_partner.py | "_name = 'res.partner'" | Community/base. One model for customers and vendors. |
| Odoo 19 | customer vs vendor flag | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/partner.py | "supplier_rank = fields.Integer(default=0, copy=False)" | Also `customer_rank`. account module (Community). |
| Odoo 19 | list modified-since / create | VERIFIED source+doc | see cross-cutting (write_date, /json/2) | — | `search_read` with `write_date` domain; `create`. |
| NetSuite | `customer`, `vendor` REST records | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Table rows "Customer" / "Vendor", Entities, REST Web Services ✓ | Create/list/get/patch. |
| NetSuite | `lastmodifieddate` field on customer | VERIFIED doc | https://system.netsuite.com/help/helpcenter/en_US/srbrowser/Browser2026_1/script/record/customer.html | "Returns the date on which the customer record was last modified." | Records Browser (SuiteScript). REST filterability of this field UNVERIFIED; SuiteQL fallback is safe. |
| Zoho Inv. | `contacts` (customer or vendor) | VERIFIED doc | https://www.zoho.com/inventory/api/v1/contacts/ | "A contact is either a customer or vendor." | POST /contacts creates; `contact_type` customer/vendor. No modified-since filter (sort only). |
| ERPNext | `Customer`, `Supplier` doctypes | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/selling/doctype/customer/customer.json | `"name": "Customer"`, `"track_changes": 1` | Supplier: buying/doctype/supplier/supplier.json. REST list with `modified` filter + POST create. |

### A-Q2. Vendor bank account details + change history

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `res.partner.bank` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/odoo/addons/base/models/res_bank.py | "_name = 'res.partner.bank'" / "_description = 'Bank Accounts'" | Base (Community). Fields acc_number, bank_id, partner_id. |
| Odoo 19 | bank change history (chatter tracking) | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/res_partner_bank.py | "_inherit = ['res.partner.bank', 'mail.thread', 'mail.activity.mixin']" | acc_number, bank_id, partner_id, acc_holder_name all `tracking=True`. History readable via `mail.tracking.value` (mail module, Community). |
| NetSuite | Entity Bank Details (Electronic Bank Payments SuiteApp) | VERIFIED doc (partial) | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_N1590309.html | "ensure that the following options are cleared on the Entity Bank Details record type" | SuiteApp custom record, not a standard REST record (absent from SOAP/REST supported-records table). Internal ID `customrecord_2663_entity_bank_details` UNVERIFIED in Oracle docs. Doc: created "By providing a unique parent ID when using SuiteScript, CSV import, web services". |
| NetSuite | bank details change log | VERIFIED doc (UI) | same | "track the status of a deleted, removed, or reassigned entity bank" | "Bank Details Logs" column in UI. API access UNVERIFIED. |
| NetSuite | System notes (audit) over API | VERIFIED doc: search only | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_1500043125.html | "System notes are only exposed as a search." | REST record sublists: "Read-only sublists, including system notes, are not supported in REST" (intercompany JE page). SuiteQL `systemnote` table: UNVERIFIED in official docs (only third-party/community). |
| Zoho Inv. | contact bank details | NOT in Inventory API | https://www.zoho.com/inventory/api/v1/contacts/ | no "bank" field/endpoint on the page | Zoho **Books** has it: https://www.zoho.com/books/api/v3/contacts/ "Get a contact bank account GET /contacts/{contact_id}/bankaccount/{bank_account_id}". No audit endpoint found. |
| ERPNext | `Bank Account` with `party_type`/`party` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/bank_account/bank_account.json | fields `party_type` (Link DocType), `party` (Dynamic Link), `iban`, `bank_account_no` | Same on version-16. |
| ERPNext | change history (`Version` doctype) | VERIFIED source | https://github.com/frappe/frappe/blob/version-15/frappe/core/doctype/version/version.json | fields `ref_doctype`, `docname`, `data` | Bank Account has `"track_changes": 1`, so every edit writes a Version row readable via /api/resource/Version. |

### A-Q3. Intercompany

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | Inter-Company Transactions feature | VERIFIED doc | https://github.com/odoo/documentation/blob/19.0/content/applications/general/companies/multi_company.rst | "Automatically create a bill/refund when a company confirms an invoice/credit note" | Also creates SO from PO, PO from SO, "Synchronize Stock Moves". |
| Odoo 19 | module `account_inter_company_rules` = **Enterprise-only** | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/base_setup/views/res_config_settings_views.xml | `<field name="module_account_inter_company_rules" widget="upgrade_boolean"/>` | Module absent from Community repo (404). No intercompany JE object; plain account.move per company. |
| NetSuite | `intercompanyjournalentry` REST record | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_0902090936.html | "The record ID for the intercompany journal entry REST record is intercompanyjournalentry." | OneWorld only. System notes sublist not in REST. |
| NetSuite | Advanced Intercompany Journal Entry REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Row "Advanced Intercompany Journal Entry", Transactions, REST ✓ | Oracle notes 2026.1 changes to AICJE REST requests (not read). |
| NetSuite | `intercompanytransferorder` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_0822103427.html | "There are no prerequisites for using the record in REST." | Needs Locations + Multi-Location Inventory; OneWorld. |
| NetSuite | Automated Intercompany Management | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_N1486393.html | "enables you to manage intercompany transactions and automatically generate elimination journal entries" | OneWorld feature. |
| NetSuite | Paired intercompany transactions | VERIFIED doc (UI) | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_158989895273.html | "create a link between the two documents through the Paired Intercompany Transaction field" | REST exposure of the pairing field UNVERIFIED (page says nothing on APIs). |
| Zoho Inv. | any inter-org feature | DOES NOT EXIST (API) | https://www.zoho.com/inventory/api/v1/introduction/ | no "intercompany" in full API nav | Each organization is separate; only transfers between locations inside one org. |
| ERPNext | inter-company Sales/Purchase Invoice | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/sales_invoice/sales_invoice.json | field `inter_company_invoice_reference` (Link Purchase Invoice) | Plus `is_internal_customer`, `represents_company`. Purchase Invoice links back. Community/open source. Same on v16. |
| ERPNext | Inter Company Journal Entry | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/journal_entry/journal_entry.json | voucher_type option "Inter Company Journal Entry"; field `inter_company_journal_entry_reference` | Same on v16. |

### A-Q4. Inventory transfer between locations/entities

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | internal transfer = `stock.picking` with type code `internal` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/stock/models/stock_picking.py | "('internal', 'Internal Transfer')" | Community. Needs multi-locations group. |
| Odoo 19 | cross-company stock sync | Enterprise-only | multi_company.rst (above) | "Automatically synchronize stock moves between companies" | Part of inter-company rules (Enterprise). |
| NetSuite | `transferorder` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Row "Transfer Order", Transactions, REST ✓ | Within a subsidiary. |
| NetSuite | `intercompanytransferorder` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_0822103427.html | "{{REST_SERVICES}}/record/v1/intercompanytransferorder" | Across subsidiaries (OneWorld). |
| Zoho Inv. | `transferorders` (locations only) | VERIFIED doc | https://www.zoho.com/inventory/api/v1/transferorders/ | "transfer stock from one location to another" | Fields from_location_id/to_location_id. Not across orgs. |
| ERPNext | Stock Entry purpose "Material Transfer" | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/stock/doctype/stock_entry/stock_entry.json | purpose options "Material Issue|Material Receipt|Material Transfer|…" | Between warehouses. |
| ERPNext | inter-company Delivery Note → Purchase Receipt | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/stock/doctype/delivery_note/delivery_note.json | field `inter_company_reference` (Link Purchase Receipt) | Purchase Receipt `inter_company_reference` links Delivery Note. |

### A-Q5. Customer returns and credit notes

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `account.move` move_type `out_refund` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/account_move.py | "('out_refund', 'Customer Credit Note')" | Community. |
| Odoo 19 | stock return wizard `stock.return.picking` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/stock/wizard/stock_picking_return.py | "class StockReturnPicking(models.TransientModel):" | A transient wizard, not a stored record; callable over API but awkward (create wizard then call action). |
| NetSuite | `returnauthorization`, `creditmemo` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Rows "Return Authorization" / "Credit Memo", Transactions, REST ✓ | |
| Zoho Inv. | `salesreturns` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/salesreturns/ | "Create a Sales Return POST /salesreturns" | Plus "Create a Sales Return Receive". |
| Zoho Inv. | `creditnotes` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/credit-notes/ | "Create a credit note POST /creditnotes" | Apply to invoices, refunds endpoints exist. |
| ERPNext | Sales Invoice `is_return` / Delivery Note `is_return` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/sales_invoice/sales_invoice.json | fields `is_return` (Check), `return_against` (Link Sales Invoice) | Delivery Note: `is_return`, `return_against`. |

### A-Q6. Customer payments, open AR, credit limit

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `account.move.amount_residual` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/account_move.py | "amount_residual = fields.Monetary( string='Amount Due'," | Stored. |
| Odoo 19 | `account.payment` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/account_payment.py | "_name = 'account.payment'" | Community. |
| Odoo 19 | `res.partner.credit_limit` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/partner.py | "credit_limit = fields.Float( string='Credit Limit', help='Credit limit specific to this partner.'" | Company-dependent; restricted to account invoice/readonly groups. Community. |
| NetSuite | `customerpayment` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Row "Customer Payment", Transactions, REST ✓ | |
| NetSuite | invoice `amountremaining` | VERIFIED doc | https://system.netsuite.com/help/helpcenter/en_US/srbrowser/Browser2026_1/script/record/invoice.html | "Displays the total amount due for this invoice." | Records Browser field; REST name assumed same (UNVERIFIED in REST browser). |
| NetSuite | customer `creditlimit` | VERIFIED doc | https://system.netsuite.com/help/helpcenter/en_US/srbrowser/Browser2026_1/script/record/customer.html | "Enter a credit limit to define the maximum currency amount the customer is allowed…" | |
| Zoho Inv. | invoice `balance` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/invoices/ | "balance string The unpaid amount" | Contacts sortable by outstanding_receivable_amount. |
| Zoho Inv. | `customerpayments` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/customer-payments/ | "Create a payment POST /customerpayments" | |
| Zoho Inv. | credit limit | NOT in Inventory API | https://www.zoho.com/inventory/api/v1/contacts/ | no `credit_limit` on page | Zoho **Books** contacts has `credit_limit`: https://www.zoho.com/books/api/v3/contacts/ "The maximum credit amount that can be allowed for the customer." |
| ERPNext | Sales Invoice `outstanding_amount`, `Payment Entry` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/payment_entry/payment_entry.json | `"name": "Payment Entry"`; SI field `outstanding_amount` (Currency) | |
| ERPNext | credit limit per customer per company | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/selling/doctype/customer_credit_limit/customer_credit_limit.json | field `credit_limit` (Currency) in child table `credit_limits` | Child of Customer. |

### A-Q7. Currency exchange rates

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `res.currency.rate` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/odoo/addons/base/models/res_currency.py | "_name = 'res.currency.rate'" / "help='The rate of the currency to the currency of rate 1'" | Base. Per-date (`name`), per-company. `rate` is Float. |
| NetSuite | `currencyrate` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_0715014257.html | "The record ID for a currency rate REST record is currencyrate." | Requires Multiple Currencies feature. Consolidated Exchange Rate also REST ✓. |
| Zoho Inv. | exchange rate history API | NOT in Inventory API | https://www.zoho.com/inventory/api/v1/currency/ | only "Create a Currency POST /settings/currencies" …; currency carries `exchange_rate`, `effective_date` | Zoho **Books** has it: https://www.zoho.com/books/api/v3/currency/ "List exchange rates GET /settings/currencies/{currency_id}/exchangerates" |
| ERPNext | `Currency Exchange` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/setup/doctype/currency_exchange/currency_exchange.json | fields `from_currency`, `to_currency`, `exchange_rate` (Float) | track_changes 0. |

### A-Q8. Items and price lists

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `product.pricelist`, `product.pricelist.item` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/product/models/product_pricelist_item.py | "_name = 'product.pricelist.item'" / "_description = \"Pricelist Rule\"" | Community product module. Items: product.template / product.product, create via /json/2. |
| NetSuite | items (e.g. Inventory Item) REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Row "Inventory Item (including Lot Numbered and Serialized)", REST ✓ | |
| NetSuite | `pricelevel` REST; Price Book REST-only | VERIFIED doc | same | Rows "Price Level" (Other Lists) REST ✓; "Price Book" REST ✓, SOAP – | Item pricing sublist detail UNVERIFIED (REST browser not reachable). |
| Zoho Inv. | `items` create | VERIFIED doc | https://www.zoho.com/inventory/api/v1/items/ | "Create an item POST /items" | |
| Zoho Inv. | price lists = `pricebooks` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/pricelists/ | "Create a pricebook POST /pricebooks" | Types per_item / fixed_percentage. |
| ERPNext | `Item Price` / `Price List` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/stock/doctype/item_price/item_price.json | fields `item_code`, `price_list`, `price_list_rate` | Item: stock/doctype/item/item.json. |

### A-Q9. Users and roles (access review)

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `res.users.group_ids` / `all_group_ids` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/odoo/addons/base/models/res_users.py | "group_ids = fields.Many2many('res.groups', … help=\"Groups explicitly assigned to the user\")" | **Renamed in 19** (was `groups_id`). `all_group_ids` includes implied groups. `res.groups` in res_groups.py. |
| NetSuite | `employee` REST, roles sublist | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_161886175135.html | "The following sublists have different functionality through REST web services:" (lists roles) | Behaviour of `roles` sublist in REST not documented on page. Needs Advanced Employee Permissions etc. |
| NetSuite | `role` record | search-only (SuiteScript); not in REST table | https://system.netsuite.com/help/helpcenter/en_US/srbrowser/Browser2026_1/script/record/role.html | "Role Internal ID: role" (only search joins/filters/columns listed) | No "Role" row in SOAP/REST supported-records table. Permissions per role over API: UNVERIFIED. |
| Zoho Inv. | `users` with `user_role` | VERIFIED doc | https://www.zoho.com/inventory/api/v1/users/ | "user_role string The role of the user" | List Users GET /users. Role is a label; no role-permission endpoint. |
| ERPNext | `User` + child `Has Role` | VERIFIED source | https://github.com/frappe/frappe/blob/version-15/frappe/core/doctype/user/user.json | field `roles` (Table Has Role); also `role_profile_name`, `user_type` | Has Role is a child table (`istable: 1`), read via the User doc. |

### A-Q10. Chart of accounts, balances, trial balance

| platform | object/operation | exists | URL | quote ≤15 words | notes |
|---|---|---|---|---|---|
| Odoo 19 | `account.account` | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/account/models/account_account.py | "current_balance = fields.Float(compute='_compute_current_balance')" | Community. Balance computed by `_read_group` on account.move.line (sum of `balance`, posted). |
| Odoo 19 | aggregate `account.move.line` over API | VERIFIED source | https://github.com/odoo/odoo/blob/19.0/addons/web/models/models.py | `def formatted_read_group(` | `read_group` deprecated: "Since 19.0, read_group is deprecated" (odoo/orm/models.py). |
| Odoo 19 | Trial Balance report | **Enterprise-only** | https://github.com/odoo/odoo/blob/19.0/addons/account/views/res_config_settings_views.xml | `<field name="module_account_reports" widget="upgrade_boolean"/>` | `account_reports` absent from Community (404). Build TB from move lines instead. |
| NetSuite | `account` REST | VERIFIED doc | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/article_3100712104.html | Row "Account", Lists, REST ✓ | |
| NetSuite | balances / trial balance | SuiteQL only; TB report API UNVERIFIED | https://docs.oracle.com/en/cloud/saas/netsuite/ns-online-help/section_157909186990.html | "Using SuiteQL queries, you can return a maximum of 100,000 results." | No official REST report endpoint found. SuiteQL table names (e.g. transactionaccountingline) not verified here. |
| Zoho Inv. | chart of accounts / TB | DOES NOT EXIST (Inventory) | https://www.zoho.com/inventory/api/v1/introduction/ | no accounts/reports module in API nav (`/chartofaccounts/` → 404) | Zoho **Books**: https://www.zoho.com/books/api/v3/chart-of-accounts/ "List chart of accounts GET /chartofaccounts". Books trial-balance API: UNVERIFIED (no reports module in Books API nav). |
| ERPNext | `Account`, `GL Entry` | VERIFIED source | https://github.com/frappe/erpnext/blob/version-15/erpnext/accounts/doctype/gl_entry/gl_entry.json | fields `account`, `debit`, `credit`, `party_type`, `party`, `voucher_type` | Account: root_type, report_type, is_group. |
| ERPNext | Trial Balance (Script Report) via API | VERIFIED source | https://github.com/frappe/frappe/blob/version-15/frappe/desk/query_report.py | "@frappe.whitelist()" above "def run(" | Call /api/method/frappe.desk.query_report.run with report_name "Trial Balance" (report_type "Script Report" in erpnext/accounts/report/trial_balance/trial_balance.json). |

### Not verified (searched, not found in an official source)
- NetSuite REST API Browser (field-level metadata): curl to system.netsuite.com/help/helpcenter/en_US/APIs/REST_API_Browser/record/v1/{2024.2..2025.2}/index.html returned "Page Not Found".
- NetSuite Entity Bank Details internal ID `customrecord_2663_entity_bank_details`: only community posts.
- NetSuite SuiteQL `systemnote` / `transactionaccountingline` tables: only third-party sources (CData, blogs).
- NetSuite paired-intercompany field in REST.
- Zoho Books trial balance endpoint.
