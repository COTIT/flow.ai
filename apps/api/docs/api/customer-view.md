# Group customers and the customer view (WF-11)

Contracts §16.5, §16.7, §16.11. Read-only on every ERP: Sayla stores its own parties, links and runs. All amounts are decimal strings computed in SQL; nothing is converted between currencies.

## Group parties (Y2)

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/parties?kind=&q=&status=&page=&page_size=` | `integration.view` | — | paginated `Party` with links | 422 `kind`, `status` |
| POST | `/v1/workspace/{workspace}/group/parties` | `integration.reconcile` | `{"kind","label","links":[{"entity_id","ext_id"}]}` | 201 `{"data":{"party_id"}}` | 409 `party_link_taken`, 422 |
| POST | `/v1/workspace/{workspace}/group/parties/{party}/links` | `integration.reconcile` | `{"entity_id","ext_id"}` | 201 `{"data":{"link_id"}}` | 404, 409 `party_link_taken`, 422 |
| POST | `/v1/workspace/{workspace}/group/parties/{party}/links/{link}/decide` | `integration.reconcile` | `{"decision":"confirm"\|"reject","ext_id","reason"?}` + `Idempotency-Key` | `{"data":Party}` | 404, 409 `party_link_taken`, 409 `party_link_already_decided`, 422 |
| POST | `/v1/workspace/{workspace}/group/parties/scan` | `integration.reconcile` | `{"kind":"customer"}` | 202 `{"message":"ok"}` | 422 |

- `q` matches the label, the party id or a linked record id.
- Manual parties and links are `confirmed` with `match_basis` `manual`. A record (`entity`, `kind`, `ext_id`) has at most one confirmed party: 409 `party_link_taken` otherwise.
- `decide`: `ext_id` must repeat the link's record id (422 on `ext_id`); `reason` is required to reject. Only a `suggested` link can be confirmed; `reject` on a `confirmed` link unlinks it. A rejected link stays, so the scan never suggests it again.
- Scan (`group_party_scan`, daily 02:00 UTC and on demand): reads each active entity's customer masters into `partner` records (raw keeps name, tax id, email, roles only), then suggests links in SQL: equal tax id (upper case, spaces, dots and dashes removed), then equal e-mail domain plus normalised name for records the first rule left alone. A party is made only for a key found in two or more entities. Only `customer` is scanned for now.
- Customer masters: Odoo `res.partner` with `customer_rank > 0` (`vat`, `"/"` = none); NetSuite active `customer` (`vatRegNumber`, else `defaultTaxReg`, UNVERIFIED, gate W2-L11); Zoho `contacts` of type customer (edition fields `vat_reg_no`, `gst_no`, `tax_reg_no`, UNVERIFIED; at most 20 calls per read within the daily budget); ERPNext enabled `Customer` (`tax_id`, `email_id`); Sayla Office relations that are not leads (`vat_number`).

## Customer view runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/customer-view/runs` | `integration.view` | `{"party_id","date_from","date_to"}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 404 party, 422 dates |
| GET | `/v1/workspace/{workspace}/workflows/customer-view/runs/{group_run}` | `integration.view` | — | `{"data":CustomerView}` | 404 |
| GET | `/v1/workspace/{workspace}/workflows/customer-view/runs?page=&page_size=` | `integration.view` | — | paginated summaries | — |

- Dates are `YYYY-MM-DD`, `date_to` on or after `date_from`, at most 366 days. A second POST with the same question while a run is going answers 202 with that run's id.
- Sources: one per entity holding a confirmed record of the party; `skipped` with `entity_paused` or `connection_inactive`, otherwise read by job `wf11_run`; a failed ERP read is `failed` / `read_failed` and the run is `partial`.
- Reads per entity (dated in the window): Odoo `sale.order` (not cancelled), done outgoing `stock.picking`, posted `out_invoice` of the entity's company; NetSuite `salesOrder`, `itemFulfillment`, `invoice` with `entity ANY_OF` (filter grammar documented, live UNVERIFIED, gate W2-L8) and the subsidiary checked on each record; Zoho list rows of `salesorders`, `invoices` (filtered here) and `packages` (`date_start`/`date_end`); ERPNext submitted `Sales Order`, `Delivery Note`, `Sales Invoice` of the entity's company; Office orders, shipment recognitions and invoices.
- `totals`: per entity, currency and kind, `sum(amount)` and count in SQL; null amount where the ERP gives none (Odoo and Zoho deliveries). `timeline`: newest first, at most 500 rows. Both use only links confirmed at the time of the GET.
- Until live gates pass, screens and voice say "checked against documented API".
