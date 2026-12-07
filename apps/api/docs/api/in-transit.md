# Intercompany in-transit tracker (WF-10)

Contracts §16.2, §16.6, §16.7, §16.11, §16.12, §16.14. Read-only: nothing is written to any ERP; a receipt is always booked by a person in the receiving ERP (D-W06). Quantities, links, states and lateness are SQL. Default window 7 days (D-W07). Scheduled daily 05:00 UTC (W-27).

## Rules

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| GET | `/v1/workspace/{workspace}/group/in-transit-rules` | `integration.view` | — | `{"data":[InTransitRule]}` | |
| POST | `/v1/workspace/{workspace}/group/in-transit-rules` | `integration.manage` | `{"rules":[{"entity_id","counterparty_entity_id","link_rule","template"?,"window_days"?}]}` full replace | `{"message":"ok"}` | 422 |

- One rule per direction: `entity_id` ships, `counterparty_entity_id` receives (cases open there). At most 100; a direction listed twice, the same entity on both sides, an unknown `link_rule` → 422.
- `link_rule`: `ref_template` (the receipt's reference names the shipment; `template` 1..200 characters with `{shipment}`, required here and refused elsewhere), `erpnext_reference` (ERPNext `inter_company_reference` on either document; both entities must be ERPNext), `sayla_link` (the PO → SO link WF-16 recorded when it created the seller's sales order).
- `window_days` 1..365, default 7.
- 422 `rules.<i>.entity_id` when an entity is not this workspace's; 422 `rules.<i>.counterparty_entity_id` when the two entities do not name each other as counterparties both ways (`/group/entities/{entity}/counterparties`): the partner ids are how each ERP knows the other.
- Directions left out are removed with their past lines.

## Runs

| Method | Path | Permission | Body | Success | Errors |
|---|---|---|---|---|---|
| POST | `/v1/workspace/{workspace}/workflows/in-transit/runs` | `integration.view` | `{"entity_id"?,"as_of"?}` + `Idempotency-Key` | 202 `{"data":{"group_run_id"}}` | 422 |
| GET | `/v1/workspace/{workspace}/workflows/in-transit/runs/{group_run}?state=` | `integration.view` | — | `{"data":InTransitRun}` (also while running) | 404, 422 (unknown state) |
| GET | `/v1/workspace/{workspace}/workflows/in-transit/runs?page=&page_size=` | `integration.view` | — | page of `{"group_run_id","status","as_of","late","created_at"}` | |

- `entity_id`: only the rules this entity ships or receives on; none = every rule. `as_of` `YYYY-MM-DD`: the cut-off (a period end); none = today (UTC). Documents dated after it are left out whenever they were read.
- 422 field `entity_id` for another workspace's entity or when no rule covers the question; 422 `entity_not_active` for a paused entity.
- One source per entity on the covered rules: paused `entity_paused`, switched-off connection `connection_inactive`, Sayla Office and Zoho `not_supported`. A second POST of the same question while one runs answers with that run.
- Job `wf10_run` (`dedupe_key = <group_run_id>`, `concurrency_key = group:<workspace>`); the daily system job fans out one workspace job per workspace with a rule between two active entities (`dedupe_key = wf10_run:daily`).

## What one run reads (one `ext_read_runs` row per entity)

Window: the 180 days up to the cut-off. Shipments to the partner ids the entity's counterparties name (`out`), receipts from them (`in`).

| ERP | Shipments (`delivery` + `delivery_move`) | Receipts (`receipt` + `receipt_line`) | Reference | Order (`sayla_link`) |
|---|---|---|---|---|
| Odoo | `stock.picking` outgoing, done, company, `partner_id child_of` partner, `date_done` in window; `stock.move` done, `quantity` | same, incoming | receipt `origin` | shipment `sale_id`, receipt `purchase_id` (record ids; a picking of several orders carries its first); asked only when a `sayla_link` rule ships / receives through the entity, so a database without `sale_stock` / `purchase_stock` still reads for other rules |
| ERPNext | `Delivery Note` submitted, not a return, `customer`, company; read whole for `items` (`stock_qty`) | `Purchase Receipt` same, `supplier`; `received_stock_qty` | `supplier_delivery_note`; `inter_company_reference` on both | items' `against_sales_order` / `purchase_order` (names); several orders on one document = none |
| NetSuite | SuiteQL `ItemShip` lines of the subsidiary and partners (`ABS(quantity)`) | `ItemRcpt` lines | `memo` | `createdfrom` (internal id) |

Header raw: `name`, `ref`, `icr`, `order` (in the id form WF-16 writes to `external_links`: `target_id` for the sales order, `source_id` for the purchase order).

NetSuite type codes and columns are UNVERIFIED until gate W2-L4; intercompany transfer orders are not read yet. ERPNext `inter_company_reference` per A-Q4 (gate E-L13). Zoho packages and receives are not read (plan PARTIAL, Z-L7).

## Lines (`in_transit_lines`, one `INSERT … SELECT` per run, never updated)

Per rule whose two entities were read (`succeeded` or `partial`), each shipped line dated on or before the cut-off:

- Linked receipts (dated on or before the cut-off, from the declared partner): `ref_template` = the receipt reference contains the template with the shipment number as a whole word; `erpnext_reference` = the receipt's reference names the delivery note or the reverse; `sayla_link` = an `external_links` row of this workspace, `state = linked`, `source_model = purchase_order`, from the receiving entity's connection (`source_id` = the receipt's `order`) to the shipping entity's (`target_id` = the shipment's `order`). A shipment with no `order` is `unlinked`; a link still `pending` or in `conflict` links nothing (`open`).
- Received = sum of the linked receipt's lines of the same item: a confirmed group item (Y2 `item` links) or, on one connection, the same item id. No group item → listed with `item_party_id = null`, nothing counted.
- `open_qty = greatest(shipped − received, 0)`; `days_in_transit` = cut-off − shipped date.
- State: `unlinked` (the rule cannot link this shipment), `ambiguous` (two or more receipts name it: listed with their ids, nothing counted), `open` (nothing received), `partly_received`, `received`, `over_received`.
- `late` (at read time) = `open` or `partly_received` and `days_in_transit > window_days`.

## Cases

One per shipment and reason on the receiving entity, citing its read run: `in_transit_late`, `in_transit_over_received`; subject `transit:<ship entity_id>:<shipment ext_id>`; evidence `shipment`, `ship_entity_id`, `line_ids`, `summary`. Unlinked and ambiguous lines are not cased. A later fully succeeded run on the same rules that no longer shows the subject for that reason closes it `resolved_verified`.

## InTransitRun

```json
{ "group_run_id": "…", "status": "running|succeeded|partial|failed", "as_of": "2026-11-30", "sources": [GroupRunSource],
  "counts": { "open": 2, "partly_received": 1, "received": 1, "over_received": 1, "unlinked": 0, "ambiguous": 1 },
  "lines": [ { "entity_id": "…", "counterparty_entity_id": "…", "shipment_label": "WH/OUT/00021", "item_label": "Maize flour 2kg",
               "item_party_id": "…|null", "shipped_on": "2026-11-18", "shipped_qty": "10", "received_qty": "6", "open_qty": "4",
               "days_in_transit": 12, "late": true, "state": "partly_received", "case_id": "…|null" } ] }
```

Up to 500 lines, late first. Until live gates pass, screens and voice say "checked against documented API".
