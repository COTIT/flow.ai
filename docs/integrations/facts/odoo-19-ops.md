# Odoo 19 operations facts pack (R2: R2-O1–R2-O11, for WF-02..WF-07)

Retrieved 2026-11-20. This pack holds facts only. Each fact cites an official source. Anything a source does not state is marked **UNVERIFIED**.

**Sources**
- **Source code:** `odoo/odoo` branch `19.0`, pinned at commit [`61d8ae93ae5d`](https://github.com/odoo/odoo/tree/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f), the same commit as the R1 pack. Every line link below points at that commit, so line numbers stay stable.
  - Short form used below: `GH/<path>#Lx` = `https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/<path>#Lx`.
- **Docs:** "External JSON-2 API", Odoo 19.0, <https://www.odoo.com/documentation/19.0/developer/reference/external_api.html> (called **[DOC]**). Odoo 20.0 version: <https://www.odoo.com/documentation/20.0/developer/reference/external_api.html> (called **[DOC20]**).
- **Functional docs:** "Control policies", <https://www.odoo.com/documentation/19.0/applications/inventory_and_mrp/purchase/manage_deals/control_bills.html> (**[DOC-BILLS]**). "Automation rules", <https://www.odoo.com/documentation/19.0/applications/studio/automated_actions.html> (**[DOC-AUTO]**). "Webhooks", <https://www.odoo.com/documentation/19.0/applications/studio/automated_actions/webhooks.html> (**[DOC-HOOKS]**).
  - **Caveat on doc pages:** the fetch tool returned the body of these pages as a summary, not verbatim text. Facts that rest **only** on a doc page are therefore marked **PARTIAL**. Facts read in the source code are not affected.

**What each verdict means** (same as `odoo-19.md`)
- **VERIFIED:** read directly in the cited source.
- **PARTIAL:** some of it is verified and the rest is listed as UNVERIFIED.
- **UNVERIFIED:** no official statement was found.

Nothing in this pack was run against a live Odoo instance. That is live gate L1.

**Transport:** every call below uses the JSON-2 transport in [`odoo-19.md` §0](odoo-19.md#0-json-2-transport-shared-by-every-operation-below), which this pack does not repeat. `search_read` / `read` arguments are in `odoo-19.md` O1.

**Module rule:** a field added by a module (for example `purchase_stock`, `sale_stock`) exists only when that module is installed. Check it with `fields_get` (R2-O9) before you request it. `odoo-19.md` O4 explains what happens when a requested field does not exist.

---

## R2-O1. Receipts: `stock.picking`, `stock.move`, `stock.move.line` (WF-02) — **VERIFIED (code)**

### `stock.picking.type.code` (how to tell a receipt from a delivery)

| Fact | Source |
|---|---|
| `code = Selection([('incoming','Receipt'),('outgoing','Delivery'),('internal','Internal Transfer')], default='incoming', required=True)` | [GH/addons/stock/models/stock_picking.py#L41](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L41) |
| `stock.picking.picking_type_code = Selection(related='picking_type_id.code')`. It is related and not stored | [stock_picking.py#L624-L626](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L624-L626) |

### `stock.picking`

| Field | Definition | Source |
|---|---|---|
| `state` | `draft`, `waiting` (Waiting Another Operation), `confirmed` (Waiting), `assigned` (Ready), `done`, `cancel`. `compute='_compute_state'`, `store=True`, `tracking=True` | [stock_picking.py#L574-L587](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L574-L587) |
| `date_done` | `Datetime('Date of Transfer')`. Help text: "Date at which the transfer has been processed or cancelled." | [stock_picking.py#L605](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L605) |
| `date_done` written | `_action_done` writes `{'date_done': fields.Datetime.now(), 'priority': '0'}` after moving the moves to done | [stock_picking.py#L1300-L1311](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1300-L1311) |
| `scheduled_date` | Stored compute, indexed | [stock_picking.py#L594-L597](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L594-L597) |
| `origin` | `Char('Source Document')` | [stock_picking.py#L555-L557](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L555-L557) |
| `backorder_id`, `return_id` | Links to the backorder origin and to the returned picking | [stock_picking.py#L559-L566](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L559-L566) |
| `move_ids` | `One2many('stock.move','picking_id')` | [stock_picking.py#L616](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L616) |
| `partner_id`, `company_id` | `company_id` is related to `picking_type_id.company_id` and stored | [stock_picking.py#L630-L635](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L630-L635) |
| `purchase_id` (`purchase_stock`) | `Many2one('purchase.order', related='move_ids.purchase_line_id.order_id', readonly=True)`. Related, **not stored** | [GH/addons/purchase_stock/models/stock.py#L13-L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock.py#L13-L15) |

### `stock.move`

| Field | Definition | Source |
|---|---|---|
| `state` | `draft` (New), `waiting`, `confirmed`, `partially_available`, `assigned`, `done`, `cancel`. Not a compute | [GH/addons/stock/models/stock_move.py#L107-L120](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L107-L120) |
| `product_uom_qty` | 'Demand', in `product_uom` | [stock_move.py#L58-L65](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L58-L65) |
| `product_uom` | `Many2one('uom.uom', "Unit", required=True)` | [stock_move.py#L67-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L67-L70) |
| `product_qty` | 'Real Quantity': the demand in the product's **default** UoM. `digits=0`, stored | [stock_move.py#L54-L57](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L54-L57) |
| `quantity` | Stored compute. Docstring: "the sum of the move lines `quantity`", in `product_uom` | [stock_move.py#L171-L172](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L171-L172), [#L421-L433](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L421-L433) |
| `date` | 'Date Scheduled'. Help: "Scheduled date until move is done, then date of actual move processing". `_action_done` writes `{'state': 'done', 'date': fields.Datetime.now()}` | [stock_move.py#L28-L30](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L28-L30), [#L2306](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2306) |
| `location_id`, `location_dest_id`, `location_final_id` | Source, intermediate destination, and final destination of a move chain | [stock_move.py#L75-L90](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L75-L90) |
| `picking_id`, `origin`, `reference`, `is_inventory` | `reference` is a stored compute | [stock_move.py#L106](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L106), [#L130](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L130), [#L151](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L151), [#L183](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L183) |
| `purchase_line_id` (`purchase_stock`) | `Many2one('purchase.order.line', ondelete='set null', readonly=True)`, stored | [GH/addons/purchase_stock/models/stock_move.py#L15-L17](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock_move.py#L15-L17) |

### `stock.move.line` (the detailed operation: lot, package, actual quantity)

| Field | Definition | Source |
|---|---|---|
| `move_id`, `picking_id` | Links to the parent move and picking | [GH/addons/stock/models/stock_move_line.py#L22-L30](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L22-L30) |
| `product_uom_id` | `Many2one('uom.uom','Unit', required=True)`. Note the name: **`product_uom_id`** here, against **`product_uom`** on `stock.move` | [stock_move_line.py#L33-L36](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L33-L36) |
| `quantity` | In `product_uom_id`, stored | [stock_move_line.py#L38-L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L38-L40) |
| `quantity_product_uom` | 'Quantity in Product UoM', stored compute | [stock_move_line.py#L41-L43](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L41-L43) |
| `lot_id` | `Many2one('stock.lot')` | [stock_move_line.py#L49](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L49) |
| `date` | Help: "Creation date of this move line until updated due to: quantity being increased, 'picked' status has updated, or move line is done." | [stock_move_line.py#L61-L63](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L61-L63) |
| `state` | `related='move_id.state', store=True` | [stock_move_line.py#L84](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L84) |
| `reference`, `origin` | Related to the move | [stock_move_line.py#L90-L92](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L90-L92) |

---

## R2-O2. Purchase order and line: received and billed quantities (WF-02) — **VERIFIED (code)**

### `purchase.order.line`

| Field | Definition | Source |
|---|---|---|
| `qty_received_method` | Base selection is `[('manual','Manual')]`. `purchase_stock` adds `('stock_moves','Stock Moves')` | [GH/addons/purchase/models/purchase_order_line.py#L68-L71](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L68-L71); [GH/addons/purchase_stock/models/purchase_order_line.py#L25](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order_line.py#L25) |
| Method rule | Base: product `type` in (`consu`,`service`) gives `manual`. With `purchase_stock`: `type == 'consu'` gives `stock_moves` (non-display lines) | [purchase_order_line.py#L226-L231](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L226-L231); [purchase_stock/…/purchase_order_line.py#L37-L41](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order_line.py#L37-L41) |
| `qty_received` | `Float("Received Qty", compute, inverse, compute_sudo=True, store=True, digits='Product Unit')`, in the line's `product_uom_id` | [purchase_order_line.py#L72](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L72) |
| `qty_received` with `stock_moves` | The sum over the line's moves with `state == 'done'`, converted to `line.product_uom_id` (`rounding_method='HALF-UP'`). Purchase returns are subtracted (when `to_refund` or no origin). Dropship-return and `_should_count_for_quantity_received()` edge cases are skipped | [purchase_stock/…/purchase_order_line.py#L55-L80](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order_line.py#L55-L80) |
| `qty_received` with `manual` | `qty_received_manual` | [purchase_order_line.py#L251-L258](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L251-L258) |
| `invoice_lines` | `One2many('account.move.line','purchase_line_id', string="Bill Lines")` | [purchase_order_line.py#L63](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L63) |
| `qty_invoiced` | `Float("Billed Qty", compute='_compute_qty_invoiced', store=True)` | [purchase_order_line.py#L66](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L66) |
| `qty_invoiced` rule | The sum over `invoice_lines` whose bill `state` is **not `cancel`** (or whose `payment_state == 'invoicing_legacy'`). `in_invoice` adds and `in_refund` subtracts, converted to the line UoM with `round=False`. **Draft bills count.** | [purchase_order_line.py#L197-L207](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L197-L207) |
| `qty_to_invoice` | Stored. If the order `state == 'purchase'`: when `product_id.purchase_method == 'purchase'` it is `product_qty - qty_invoiced`; otherwise it is `qty_received - qty_invoiced`. In any other order state it is `0` | [purchase_order_line.py#L74-L75](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L74-L75), [#L171-L184](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order_line.py#L171-L184) |
| `move_ids` (`purchase_stock`) | `One2many('stock.move','purchase_line_id')` | [purchase_stock/…/purchase_order_line.py#L28](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order_line.py#L28) |

### `purchase.order`

| Field | Definition | Source |
|---|---|---|
| `state` | `draft` (RFQ), `sent`, `to approve`, `purchase`, `cancel`. There is no `done` state in 19.0 | [GH/addons/purchase/models/purchase_order.py#L105-L111](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L105-L111) |
| `invoice_status` | `no` (Nothing to Bill), `to invoice` (Waiting Bills), `invoiced` (Fully Billed). Stored | [purchase_order.py#L127-L130](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L127-L130) |
| `invoice_status` rule | State not `purchase` gives `no`. Any non-display line with `qty_to_invoice ≠ 0` (at "Product Unit" precision) gives `to invoice`. All zero **and** `invoice_ids` present gives `invoiced`. Otherwise `no` | [purchase_order.py#L46-L68](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L46-L68) |
| `invoice_ids`, `invoice_count` | Stored compute = `order_line.invoice_lines.move_id` | [purchase_order.py#L70-L75](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L70-L75), [#L125-L126](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_order.py#L125-L126) |
| `picking_ids` (`purchase_stock`) | Stored compute = `order_line.move_ids.picking_id` | [GH/addons/purchase_stock/models/purchase_order.py#L22](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L22), [#L44-L47](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L44-L47) |
| `receipt_status` (`purchase_stock`) | `pending`, `partial`, `full`, or `False`. No pickings (or all cancelled) gives `False`. All done/cancel gives `full`. Any done gives `partial`. Otherwise `pending` | [purchase_stock/…/purchase_order.py#L35-L39](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L35-L39), [#L69-L78](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/purchase_order.py#L69-L78) |

### Product control policy (drives `qty_to_invoice`)

| Fact | Source |
|---|---|
| `product.template.purchase_method = Selection([('purchase','On ordered quantities'),('receive','On received quantities')], string="Control Policy", store=True)` | [GH/addons/purchase/models/product.py#L14-L19](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/product.py#L14-L19) |
| Compute: `service` gives `purchase`. Any other type gives `default_get(['purchase_method'])`, falling back to `'receive'` | [product.py#L22-L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/product.py#L22-L29) |

---

## R2-O3. Vendor bills: `account.move` / `account.move.line` (WF-02) — **VERIFIED (code)**

| Field | Definition | Source |
|---|---|---|
| `move_type` | `entry`, `out_invoice`, `out_refund`, `in_invoice` (Vendor Bill), `in_refund` (Vendor Credit Note), `out_receipt`, `in_receipt`. Indexed | [GH/addons/account/models/account_move.py#L143-L160](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L143-L160) |
| `state` | `draft`, `posted`, `cancel` | [account_move.py#L130-L142](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L130-L142) |
| `payment_state` | Stored compute. Values: `not_paid`, `in_payment`, `paid`, `partial`, `reversed`, `blocked`, `invoicing_legacy` | [account_move.py#L49-L57](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L49-L57), [#L606-L612](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L606-L612) |
| `payment_state` rule | A `blocked` or `invoicing_legacy` value is kept as it is. An invoice qualifies for payment computation when `posted`, or `draft` with a non-zero total. Anything else gets `not_paid` | [account_move.py#L1248-L1264](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L1248-L1264) |
| `account.move.line.purchase_line_id` | `Many2one('purchase.order.line', ondelete='set null', copy=False)`, stored, indexed | [GH/addons/purchase/models/account_invoice.py#L525-L531](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/account_invoice.py#L525-L531) |
| `account.move.line.purchase_order_id` | `related='purchase_line_id.order_id'`, **not stored** | [account_invoice.py#L531](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/account_invoice.py#L531) |
| `account.move.purchase_id` | `store=False`. It is a form helper used to fill lines from a PO, **not a stored link** | [account_invoice.py#L22-L24](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/account_invoice.py#L22-L24) |

- **Consequence:** the reliable bill→PO link is `account.move.line.purchase_line_id`, or reading `purchase.order.invoice_ids`. Filter bill lines with `[('purchase_line_id.order_id','=',po_id)]`.

---

## R2-O4. Native bill controls and 3-way match (WF-02) — **PARTIAL**

**What Odoo Community 19.0 has in source (VERIFIED):**

| Control | Fact | Source |
|---|---|---|
| Control policy | `purchase_method` decides whether `qty_to_invoice` follows ordered or received quantity (R2-O2) | [GH/addons/purchase/models/product.py#L14-L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/product.py#L14-L29) |
| 3-way matching setting | `res.config.settings.module_account_3way_match = Boolean("3-way matching: purchases, receptions and bills")`. A `module_*` setting installs module `account_3way_match` | [GH/addons/purchase/models/res_config_settings.py#L17](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/res_config_settings.py#L17) |
| Module location | `addons/account_3way_match/__manifest__.py` returns **404** in `odoo/odoo` at the pinned commit, so the module is **not** in the Community repository | GitHub raw fetch, 404 (2026-11-20) |
| Payment block | `account.move.action_toggle_block_payment()` sets `payment_state = 'blocked'`. It refuses when the state is already `paid` or `in_payment` ("You can't block a paid invoice."), and toggles back to `not_paid` plus recompute | [GH/addons/account/models/account_move.py#L6455-L6464](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L6455-L6464) |
| What the block stops | `action_force_register_payment` raises `UserError("You cannot register payments for blocked invoices.")`. `action_register_payment` calls it for posted moves | [account_move.py#L6155-L6165](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L6155-L6165) |
| Remote call | `action_toggle_block_payment` has no `_` prefix and no `@api.private`, so JSON-2 can call it (with `ids`) | rule at [GH/odoo/service/model.py#L45-L71](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/service/model.py#L45-L71) |
| Manual matching view | `purchase.bill.line.match` (`_auto = False`, a SQL view) puts PO lines and bill lines side by side (`pol_id`, `aml_id`, `qty_invoiced`, `qty_to_invoice`, `line_amount_untaxed`, `state`). Actions: `action_match_lines`, `action_add_to_po` | [GH/addons/purchase/models/purchase_bill_line_match.py#L10-L35](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_bill_line_match.py#L10-L35), [#L163](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_bill_line_match.py#L163), [#L202](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/models/purchase_bill_line_match.py#L202) |

**What the docs say about 3-way matching (PARTIAL: [DOC-BILLS], from a summary):**
- Enable it at Purchase › Configuration › Settings › Invoicing › "3-way matching".
- It adds a **"Should Be Paid"** field on the vendor bill (Other Info tab), with values **Yes / No / Exception**:
  - bills created from a PO start at Yes;
  - editing a draft bill sets Exception;
  - No is set after payment.
- The page says Exception "does not block the changes or display an error message".
- **UNVERIFIED:**
  - the technical field name of "Should Be Paid" and its selection keys;
  - whether it blocks payment registration;
  - the edition it needs (the module is absent from Community source, so it is presumably Enterprise, but no source states this).

---

## R2-O5. Stock levels and recent movements (WF-04) — **VERIFIED (code)**

### `stock.quant`

| Field | Definition | Source |
|---|---|---|
| `location_id` | Required, indexed | [GH/addons/stock/models/stock_quant.py#L57-L60](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L57-L60) |
| `warehouse_id` | `related='location_id.warehouse_id'` | [stock_quant.py#L61](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L61) |
| `lot_id`, `package_id`, `owner_id` | Quant dimensions | [stock_quant.py#L64-L77](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L64-L77) |
| `quantity` | Help: "in the default unit of measure of the product". `readonly` | [stock_quant.py#L78-L81](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L78-L81) |
| `reserved_quantity` | Default UoM, `readonly`, `required` | [stock_quant.py#L82-L86](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L82-L86) |
| `available_quantity` | **Exists.** Compute, **not stored**: `quantity - reserved_quantity` | [stock_quant.py#L87-L90](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L87-L90), [#L120-L122](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L120-L122) |
| `in_date` | Incoming date, required | [stock_quant.py#L91](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L91) |

### `stock.location` and `stock.warehouse`

| Fact | Source |
|---|---|
| `usage` values: `supplier`, `view`, `internal`, `customer`, `inventory` (Inventory Loss), `production`, `transit`. Default `internal`. Help: "Internal: Physical locations inside your warehouses" | [GH/addons/stock/models/stock_location.py#L32-L46](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_location.py#L32-L46) |
| `stock.location.warehouse_id`: a stored compute. It is the warehouse whose `view_location_id` is a parent of the location | [stock_location.py#L85](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_location.py#L85), [#L160-L168](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_location.py#L160-L168) |
| `stock.warehouse`: `view_location_id` (usage `view`), `lot_stock_id` (usage `internal`, the main stock location), `code` (5 characters), `in_type_id`, `out_type_id` | [GH/addons/stock/models/stock_warehouse.py#L42-L50](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_warehouse.py#L42-L50), [#L75-L76](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_warehouse.py#L75-L76) |

### `product.product` quantity fields (all compute, **not stored**, `compute_sudo=False`)

Fields at [GH/addons/stock/models/product.py#L51-L109](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L51-L109). The compute is `_compute_quantities` → `_compute_quantities_dict`, [product.py#L145-L274](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L145-L274).

| Field | Formula (from `_compute_quantities_dict`) | Source |
|---|---|---|
| `qty_available` | Σ `stock.quant.quantity` over the location domain. If `to_date` is in the past, done move lines after `to_date` are subtracted or added back | [product.py#L230-L231](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L230-L231), [#L261-L264](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L261-L264) |
| `free_qty` | `qty_available − Σ reserved_quantity − expired unreserved` (expiry only with the `with_expiration` context) | [product.py#L268](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L268) |
| `incoming_qty` / `outgoing_qty` | Σ `stock.move.product_qty` for moves in state `waiting`, `confirmed`, `assigned`, `partially_available` that enter or leave the locations. Optional `from_date`/`to_date` filter on `stock.move.date` | [product.py#L216-L229](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L216-L229), [#L269-L270](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L269-L270) |
| `virtual_available` | `qty_available + incoming_qty − outgoing_qty − expired unreserved` | [product.py#L271-L273](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L271-L273) |
| Rounding | Each value goes through `product.uom_id.round(...)`, in the product's default UoM | [product.py#L267-L273](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L267-L273) |
| Services | `type == 'service'` gives 0 for all | [product.py#L151-L161](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L151-L161) |
| Context keys | `lot_id`, `owner_id`, `package_id`, `from_date`, `to_date`, `location`, `warehouse_id` (`@api.depends_context`) | [product.py#L145-L150](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L145-L150) |
| Location scope | `warehouse_id` context → that warehouse's `view_location_id` subtree. `location` context → that location subtree (`strict` → exactly those ids). **No context → the `view_location_id` of every warehouse of `env.companies`** (all descendants via recursive SQL). The field help says "any Stock Location with 'internal' type"; the code uses warehouse view locations | [product.py#L350-L403](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L350-L403), [#L405-L445](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/product.py#L405-L445) |

- **Over JSON-2:** send the scope in `context`, for example `{"context":{"warehouse_id": 1}}` on `product.product/read` or `search_read`.
  - That the JSON-2 `context` reaches `self.env.context` is stated in [DOC] ("context" key) and covered in `odoo-19.md` §0.
  - The exact effect has not been checked live (L1).

### "Recent movements"

- Use `stock.move.line` (or `stock.move`) with `state='done'`, ordered by `date desc`.
- On done moves and done move lines, `date` is the processing time (R2-O1).
- `location_usage` and `location_dest_usage` are related fields on both models ([stock_move.py#L91-L92](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L91-L92), [stock_move_line.py#L74-L75](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L74-L75)).
- `is_inventory` marks inventory adjustments ([stock_move_line.py#L86](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L86)).

---

## R2-O6. Sales: `sale.order`, deliveries, customer invoices (WF-05) — **VERIFIED (code)**

| Fact | Source |
|---|---|
| `sale.order.state`: `draft` (Quotation), `sent`, `sale` (Sales Order), `cancel`. There is no `done` state in 19.0 | [GH/addons/sale/models/sale_order.py#L26-L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L26-L31), [#L71-L76](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L71-L76) |
| `invoice_status`: `upselling`, `invoiced`, `to invoice`, `no`. Stored compute | [sale_order.py#L19-L24](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L19-L24), [#L246-L250](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L246-L250) |
| `invoice_status` rule: state not `sale` gives `no`. Otherwise it aggregates the line `invoice_status` (lines that are not down-payment and not display) | [sale_order.py#L620-L650](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L620-L650) |
| SO → invoices: `invoice_ids` is a compute, **not stored**, **with `search='_search_invoice_ids'`** (so it can be used in a domain). Value = `order_line.invoice_lines.move_id` filtered to `out_invoice`, `out_refund`, `out_receipt` | [sale_order.py#L240-L244](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L240-L244), [#L571-L579](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L571-L579) |
| Line link: `sale.order.line.invoice_lines` ↔ `account.move.line.sale_line_ids`, Many2many through table `sale_order_line_invoice_rel` | [GH/addons/sale/models/sale_order_line.py#L257-L261](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L257-L261); [GH/addons/sale/models/account_move_line.py#L12-L16](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/account_move_line.py#L12-L16) |
| Line quantities: `qty_delivered_method`, `qty_delivered`, `qty_invoiced`, `qty_to_invoice` exist on `sale.order.line` | [sale_order_line.py#L217-L250](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L217-L250) |
| SO → deliveries (`sale_stock`): `picking_ids = One2many('stock.picking','sale_id')`. `stock.picking.sale_id` is a **stored** compute = the first `move_ids.sale_line_id.order_id` | [GH/addons/sale_stock/models/sale_order.py#L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L31); [GH/addons/sale_stock/models/stock.py#L187-L195](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/stock.py#L187-L195) |
| `stock.move.sale_line_id` (`sale_stock`) | [sale_stock/…/stock.py#L17](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/stock.py#L17) |
| `delivery_status`: `pending`, `started`, `partial`, `full`, or `False`. Stored compute from picking states and line `qty_delivered` | [sale_stock/…/sale_order.py#L33-L38](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L33-L38), [#L90-L107](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L90-L107) |
| `effective_date`: stored = min `date_done` over pickings with `state == 'done'` and `location_dest_id.usage == 'customer'` | [sale_stock/…/sale_order.py#L51](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L51), [#L83-L88](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L83-L88) |
| A delivery is a picking with `picking_type_code == 'outgoing'`. "Fulfilled" = `state == 'done'`, with `date_done` as the time | R2-O1 |
| Customer invoice: `account.move` with `move_type == 'out_invoice'` (credit note `out_refund`). `state`, `payment_state` as in R2-O3 | [account_move.py#L143-L160](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L143-L160) |

---

## R2-O7. Aggregation and date/time over JSON-2 (WF-05) — **VERIFIED (code)**; [DOC] is silent on aggregation

JSON-2 can call a method only if it is public: no `_` prefix and no `@api.private` anywhere in the MRO ([GH/odoo/service/model.py#L45-L71](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/service/model.py#L45-L71)). `@api.deprecated` is Python's `warnings.deprecated`: it only warns and does **not** block remote calls ([GH/odoo/orm/decorators.py#L12-L50](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/decorators.py#L12-L50)).

| Method | Signature (19.0) | Decorators | JSON-2 callable? | Source |
|---|---|---|---|---|
| `formatted_read_group` | `(domain, groupby=(), aggregates=(), having=(), offset=0, limit=None, order=None)`. `groupby` takes `field` or `field:granularity` (`day`/`week`/`month`/`quarter`/`year`, plus `*_number` parts). `aggregates` takes `field:agg` | `@api.model`, `@api.readonly` | **Yes** (module `web`, `auto_install: True`) | [GH/addons/web/models/models.py#L800-L850](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/models/models.py#L800-L850); [GH/addons/web/__manifest__.py#L14-L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/__manifest__.py#L14-L15) |
| `formatted_read_grouping_sets` | — | `@api.model`, `@api.readonly` | Yes | [web/models/models.py#L700-L702](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/models/models.py#L700-L702) |
| `web_read_group` | — | `@api.model`, `@api.readonly` | Yes | [web/models/models.py#L347-L349](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/web/models/models.py#L347-L349) |
| `read_group` | `(domain, fields, groupby, offset=0, limit=None, orderby=False, lazy=True)` | `@api.model`, `@api.readonly`, `@api.deprecated("Since 19.0 … use … formatted_read_group …")` | Yes, but deprecated | [GH/odoo/orm/models.py#L2752-L2755](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L2752-L2755) |
| `_read_group` | — | `_` prefix | **No** (403) | [models.py#L1867](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L1867) |
| `search_count` | `(domain, limit=None)` | `@api.model`, `@api.readonly` | Yes | `odoo-19.md` O1 |

**Dates and time zones**

| Fact | Source |
|---|---|
| `Datetime` column type is `timestamp` (without time zone). `to_datetime` raises `ValueError("Datetime field expects a naive datetime")` for tz-aware values. `context_timestamp` documents stored values as "naive datetime value (expressed in UTC)" | [GH/odoo/orm/fields_temporal.py#L191-L194](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L191-L194), [#L211-L227](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L211-L227), [#L232-L246](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L232-L246) |
| JSON output is `"%Y-%m-%d %H:%M:%S"`, UTC, whole seconds | `odoo-19.md` O1 |
| `Date` fields (for example `account.move.invoice_date`, `date`) are plain `date` columns with no time zone | [fields_temporal.py#L106-L109](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L106-L109) |
| **Grouping by a datetime granularity uses `context['tz']`**: SQL `timezone(tz, timezone('UTC', col))` when `tz` is a known pytz zone. Otherwise it logs a warning and groups in UTC. Domains on datetimes compare raw UTC values | [fields_temporal.py#L80-L87](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_temporal.py#L80-L87) |

- **Money note (project rule):** Odoo aggregates are inputs only. Verzo's own totals stay in Postgres `numeric` on our side.

---

## R2-O8. Replenishment: orderpoints, vendor prices, open RFQs (WF-06) — **VERIFIED (code)**

### `stock.warehouse.orderpoint`

| Field | Definition | Source |
|---|---|---|
| `trigger` | `auto` / `manual`, default `auto` | [GH/addons/stock/models/stock_orderpoint.py#L31-L32](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L31-L32) |
| `product_min_qty`, `product_max_qty` | "Min Quantity" (triggers replenishment). "Max Quantity" (level to reach) | [stock_orderpoint.py#L56-L62](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L56-L62) |
| `route_id` | `Many2one('stock.route')`. `effective_route_id` is a non-stored compute | [stock_orderpoint.py#L76-L84](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L76-L84) |
| `qty_on_hand`, `qty_forecast` | Non-stored compute. `qty_forecast = virtual_available` (at the location, to the lead-horizon date) `+ _quantity_in_progress()` | [stock_orderpoint.py#L85-L86](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L85-L86), [#L376-L396](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L376-L396), [#L489-L495](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L489-L495) |
| `qty_to_order` | Non-stored, with a search method. It is `qty_to_order_manual` if set, else `qty_to_order_computed` (stored) | [stock_orderpoint.py#L87-L89](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L87-L89), [#L397-L400](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L397-L400) |
| Computed quantity | If `qty_forecast < product_min_qty`: `max(min,max) − (virtual_available + in_progress)`, rounded up to the `replenishment_uom_id` multiple. Otherwise 0 | [stock_orderpoint.py#L465-L480](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L465-L480) |
| `supplier_id` (`purchase_stock`) | Vendor pinned on the orderpoint | [GH/addons/purchase_stock/models/stock.py#L145](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock.py#L145) |

### Open RFQ quantity (the "in progress" count)

- `purchase_stock` overrides `_quantity_in_progress` with the sum of `purchase.order.line.product_qty` for lines in orders whose state is **`draft`, `sent` or `to approve`**, matched by orderpoint location, line final location, or the PO's picking-type destination. It is converted to the product UoM ([GH/addons/purchase_stock/models/stock.py#L322-L329](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock.py#L322-L329); [GH/addons/purchase_stock/models/product.py#L165-L193](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/product.py#L165-L193)).
- **Confirmed** POs (`purchase`) already count through their incoming moves in `virtual_available` (R2-O5).
- So Odoo's `qty_to_order` already removes both open RFQs and confirmed POs at that location.

### `action_replenish`: **it creates or updates RFQs directly**

| Step | Fact | Source |
|---|---|---|
| Entry | `action_replenish(self, force_to_max=False)`: public, record method, so JSON-2 can call it. `action_replenish_auto` sets `trigger='auto'` and then calls it | [stock_orderpoint.py#L346-L374](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L346-L374) |
| Procure | `_procure_orderpoint_confirm` builds one `Procurement` per orderpoint where `qty_to_order > 0` and runs `stock.rule.run(...)` with `from_orderpoint=True` | [stock_orderpoint.py#L696-L735](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L696-L735) |
| Buy rule | `_run_buy` looks up an existing PO with `_make_po_get_domain`: same partner, `state='draft'`, same `picking_type_id`, company, `user_id = partner.buyer_id`, currency, plus a grouping by `group_rfq`. **If one is found, it appends or merges lines into it. Otherwise it creates a new `purchase.order` as SUPERUSER.** The PO stays in `draft` (RFQ) | [GH/addons/purchase_stock/models/stock_rule.py#L95-L165](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock_rule.py#L95-L165), [#L358-L365](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock_rule.py#L358-L365) |
| No vendor | It raises `ProcurementException` "There is no matching vendor price to generate the purchase order …" | [stock_rule.py#L59-L91](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock_rule.py#L59-L91) |
| Vendor choice | `values['supplierinfo_id']`, then `orderpoint.supplier_id`, then `product._select_seller(partner, quantity, date, uom)`, then the first seller with no price check | [stock_rule.py#L174-L199](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/models/stock_rule.py#L174-L199) |
| Scheduler | `stock.rule._run_scheduler_tasks` searches orderpoints with **`trigger='auto'`** and an active product, then calls `_procure_orderpoint_confirm`. So **auto orderpoints create RFQs on Odoo's own schedule**, without any Verzo call | [GH/addons/stock/models/stock_rule.py#L694-L708](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L694-L708), [#L747-L752](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L747-L752) |

- **Consequence for WF-06** (derived from the code above): if a customer has `auto` orderpoints, Odoo already drafts RFQs.
  - Verzo creating its own PO for the same product and location would double-order, unless it reads open RFQs first (`_quantity_in_progress` does this inside Odoo).
  - Calling `action_replenish` instead of creating a PO lets Odoo dedupe into the existing draft RFQ.
  - Which cron calls `_run_scheduler_tasks`, and how often, is **UNVERIFIED** (data files not read).

### `product.supplierinfo` (module `product`)

| Field | Definition | Source |
|---|---|---|
| `partner_id` | Vendor | [GH/addons/product/models/product_supplierinfo.py#L13](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L13) |
| `min_qty` | Help: "The quantity to purchase from this vendor to benefit from the unit price", in the vendor UoM if one is set | [product_supplierinfo.py#L27-L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L27-L29) |
| `price` | `Float('Unit Price', min_display_digits='Product Price')`: not rounded on storage (see `odoo-19.md` O6) | [product_supplierinfo.py#L30-L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L30-L31) |
| `currency_id`, `date_start`, `date_end`, `product_id`, `product_tmpl_id`, `product_uom_id`, `discount` | Price validity and scope | [product_supplierinfo.py#L25](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L25), [#L36-L50](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L36-L50), [#L54](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L54) |
| `delay` | `Integer('Lead Time', default=1)`. Help: "Lead time in days between the confirmation of the purchase order and the receipt of the products" | [product_supplierinfo.py#L51-L53](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/models/product_supplierinfo.py#L51-L53) |

---

## R2-O9. Change detection and capability discovery (WF-03 / WF-07) — **PARTIAL**

### Remote-callable check (rule in R2-O7)

| Method | Decorators | JSON-2 callable? | What it does | Source |
|---|---|---|---|---|
| `fields_get(allfields=None, attributes=None)` | `@api.model` | **Yes** | Leaves out fields the user cannot read (`_has_field_access(field,'read')`, driven by field `groups`). Marks a field `readonly` if not writable | [GH/odoo/orm/models.py#L3348-L3370](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L3348-L3370) |
| `has_access(operation)` | none (record method) | **Yes** | Returns bool. With empty `ids` it checks the model-level right | [models.py#L4105-L4128](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L4105-L4128) |
| `check_access(operation)` | `@api.private  # use has_access` | **No** (403) | Raises on denial | [models.py#L4105-L4106](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L4105-L4106) |
| `check_access_rights(operation, raise_exception=True)` | `@api.model`, `@api.deprecated("… since 18.0; use check_access()")` | Yes (deprecated) | — | [models.py#L4166-L4168](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L4166-L4168) |
| `check_field_access_rights` | `@api.model`, `@api.deprecated("… use `_check_field_access` … use `fields_get`")` | Yes (deprecated) | — | [models.py#L3436-L3442](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L3436-L3442) |
| `get_metadata()` | none | Yes | Record metadata | [models.py#L3950](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/models.py#L3950) |
| `stock.rule.run_scheduler` | `@api.model` | Yes (public) | Runs procurement scheduling | [GH/addons/stock/models/stock_rule.py#L735-L736](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L735-L736) |

### Discovery models and their read rights

| Model | Read access | Source |
|---|---|---|
| `ir.module.module` (installed modules) | **`base.group_system` only** (1,1,1,1). A least-privilege bot **cannot** list installed modules. Use `fields_get` on the target models instead | [GH/odoo/addons/base/security/ir.model.access.csv#L25](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L25) |
| `ir.model` | `group_erp_manager` full; `base.group_user` **0,0,0,0** | [ir.model.access.csv#L10](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L10), [#L18](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/security/ir.model.access.csv#L18) |
| `mail.message` | `base.group_user` 1,1,1,1; `group_portal` 1,1,1,1; `group_public` read | [GH/addons/mail/security/ir.model.access.csv#L3-L5](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/security/ir.model.access.csv#L3-L5) |
| `mail.message.tracking_value_ids` | Field `groups="base.group_system"` | [GH/addons/mail/models/mail_message.py#L180-L183](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_message.py#L180-L183) |
| `mail.tracking.value` | ACL: `base.group_system` only. Docstring: "this model is admin-only". Non-admins see a tracking value only through `_filter_has_field_access` | [mail/security/ir.model.access.csv#L37](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/security/ir.model.access.csv#L37); [GH/addons/mail/models/mail_tracking_value.py#L37-L43](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_tracking_value.py#L37-L43) |

- **Change detection without polling:**
  - A non-admin bot can poll `mail.message` with `model`, `res_id` and `date` ([mail_message.py#L92](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_message.py#L92), [#L113-L114](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_message.py#L113-L114)).
  - It **cannot** read the tracked old and new values without `base.group_system`.
  - `stock.picking` (`_inherit mail.thread`, `state` tracked) and `purchase.order` / `sale.order` (state `tracking=True`) post tracking messages.
  - The record-level rule for reading `mail.message` was not traced: **UNVERIFIED**.
  - `write_date` polling (`odoo-19.md` O1) stays the primary method.

### Webhooks: automation rules (`base_automation`) and server action `webhook`

| Fact | Source |
|---|---|
| **Outgoing:** `ir.actions.server.state` includes `('webhook','Send Webhook Notification')`. Fields: `webhook_url` and `webhook_field_ids` | [GH/odoo/addons/base/models/ir_actions.py#L617](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_actions.py#L617), [#L703-L709](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_actions.py#L703-L709) |
| **Outgoing payload:** JSON object `{"_model": <model>, "_id": <record id>, "_action": "<action name>(#<action id>)"}` plus `record.read(webhook_field_ids, load=None)`, serialized with `json.dumps(sort_keys=True, default=str)`. The field help text says `'_name'`, but the **code sends `'_action'`** | [ir_actions.py#L1041-L1062](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_actions.py#L1041-L1062) |
| **Delivery:** sent **after commit** (`cr.postcommit`), cancelled on rollback. `requests.post(url, data=json, headers={'Content-Type':'application/json'}, timeout=1)`. **No signature, no auth header, no retry.** Failures and timeouts are only logged ("send and forget") | [ir_actions.py#L1064-L1084](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_actions.py#L1064-L1084) |
| Group-restricted fields in the payload give a warning ("Group-restricted fields cannot be included in webhook payloads…") | [ir_actions.py#L784-L797](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/ir_actions.py#L784-L797) |
| **Triggers** (`base.automation.trigger`): `on_create`, `on_create_or_write`, `on_write` (deprecated), `on_state_set`, `on_unlink`, `on_time*`, `on_message_*`, `on_webhook`, and others | [GH/addons/base_automation/models/base_automation.py#L173-L197](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_automation/models/base_automation.py#L173-L197) |
| **Incoming:** an `on_webhook` rule exposes `url = "<base_url>/web/hook/<webhook_uuid>"`. `action_rotate_webhook_uuid` regenerates it. `log_webhook_calls` is optional | [base_automation.py#L160-L164](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_automation/models/base_automation.py#L160-L164), [#L288-L294](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_automation/models/base_automation.py#L288-L294), [#L561-L563](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_automation/models/base_automation.py#L561-L563) |
| Who can configure automation: `base.automation` ACL `base.group_system` only | [GH/addons/base_automation/security/ir.model.access.csv#L2](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/base_automation/security/ir.model.access.csv#L2) |
| Docs (PARTIAL, summary): [DOC-AUTO] describes "Send Webhook Notification" as a POST with the selected fields. [DOC-HOOKS] says the incoming URL "is confidential". Neither states a signature, retries or limits. [DOC] does not mention webhooks | [DOC-AUTO], [DOC-HOOKS], [DOC] |

- **Consequence** (derived from the code above): outgoing webhooks are **hints only**.
  - Delivery is not guaranteed: 1 s timeout and no retry.
  - The sender is not authenticated.
  - A webhook can trigger an early poll but cannot replace the `write_date` safety net.

---

## R2-O10. Least-privilege read access per model — **PARTIAL** (ACL lines VERIFIED; combined effect with record rules UNVERIFIED)

Read = `perm_read=1` in `ir.model.access.csv`. Record rules then narrow the rows.

| Model | Lowest groups with read (file#line) | Record rules to know |
|---|---|---|
| `purchase.order`, `purchase.order.line` | `purchase.group_purchase_user` ([purchase csv#L2](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L2), [#L7](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L7)); `account.group_account_readonly` read-only ([#L4](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L4), [#L9](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L9)); `stock.group_stock_user` read-only via `purchase_stock` ([purchase_stock csv#L2-L3](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/security/ir.model.access.csv#L2-L3)) | Company rule `company_id in company_ids` ([purchase_security.xml#L42-L49](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/purchase_security.xml#L42-L49)) |
| `purchase.bill.line.match` | `purchase.group_purchase_user`, `account.group_account_readonly` ([purchase csv#L11-L12](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L11-L12)) | — |
| `account.move`, `account.move.line` | `account.group_account_readonly` ([account csv#L37](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L37), [#L39](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/ir.model.access.csv#L39)); `purchase.group_purchase_user` ([purchase csv#L25](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L25), [#L27](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/ir.model.access.csv#L27)); `sales_team.group_sale_salesman` read ([sale csv#L8-L9](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L8-L9)) | Company rule ([account_security.xml#L128-L137](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L128-L137)). **`purchase.group_purchase_user` rule: only `move_type in (in_invoice, in_refund, in_receipt)`** ([purchase_security.xml#L63-L73](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase/security/purchase_security.xml#L63-L73)). `group_account_invoice` has a see-all rule ([account_security.xml#L232-L243](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L232-L243)) |
| `sale.order`, `sale.order.line` | `account.group_account_readonly` read-only ([sale csv#L29](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L29), [#L36](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L36)); `sales_team.group_sale_salesman` ([#L32](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L32), [#L39](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir.model.access.csv#L39)) | Company rule. **`group_sale_salesman` sees only own or unassigned orders** (`user_id = user` or empty); `group_sale_salesman_all_leads` sees all ([sale ir_rules.xml#L44-L54](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/security/ir_rules.xml#L44-L54)) |
| `stock.picking` | `stock.group_stock_user` ([stock csv#L7](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L7)); `account.group_account_readonly` read-only via `stock_account` ([stock_account csv#L5](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock_account/security/ir.model.access.csv#L5)); `purchase.group_purchase_user` ([purchase_stock csv#L6](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/security/ir.model.access.csv#L6)); `sales_team.group_sale_salesman` ([sale_stock csv#L2](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/security/ir.model.access.csv#L2)). **`base.group_user` has no read** | Company rules ([stock_security.xml#L75-L165](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/stock_security.xml#L75-L165)) |
| `stock.picking.type` | `base.group_user` read ([stock csv#L9](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L9)). **This answers R1 UNVERIFIED #8** | — |
| `stock.move` | `stock.group_stock_user` ([stock csv#L14](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L14)); `account.group_account_readonly` ([stock_account csv#L7](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock_account/security/ir.model.access.csv#L7)); purchase and sale users ([purchase_stock csv#L7](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/security/ir.model.access.csv#L7), [sale_stock csv#L3](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/security/ir.model.access.csv#L3)) | Company rule |
| `stock.move.line` | **`base.group_user` 1,1,1,1** ([stock csv#L33](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L33)) | Company rule |
| `stock.quant` | **`base.group_user` read** ([stock csv#L22](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L22)) | `company_id in company_ids + [False]` ([stock_security.xml#L122-L123](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/stock_security.xml#L122-L123)) |
| `stock.location`, `stock.warehouse`, `stock.route`, `stock.rule` | `base.group_user` read ([stock csv#L3](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L3), [#L6](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L6), [#L29-L30](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L29-L30)) | Company rules |
| `stock.warehouse.orderpoint` | `stock.group_stock_user` read ([stock csv#L19](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L19)); `purchase.group_purchase_user` read ([purchase_stock csv#L13](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/purchase_stock/security/ir.model.access.csv#L13)); `sales_team.group_sale_salesman` read ([sale_stock csv#L11](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/security/ir.model.access.csv#L11)). **Write only for `stock.group_stock_manager`** ([stock csv#L20](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L20)) | Company rule |
| `product.supplierinfo` | `base.group_user` read ([product csv#L4](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/security/ir.model.access.csv#L4)) | — |
| `mail.message` | `base.group_user` (R2-O9) | Custom message access, **UNVERIFIED** |
| `ir.module.module`, `base.automation`, `mail.tracking.value` | `base.group_system` only (R2-O9) | — |

- **Group implications:** `account.group_account_readonly` implies `base.group_user` ([account_security.xml#L50-L53](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/security/account_security.xml#L50-L53)).
- **Candidate read-only bot** (derived from the ACL lines above, not tested): `account.group_account_readonly` + `stock.group_stock_user` reads every model in this table except `ir.module.module`, `base.automation` and `mail.tracking.value`. It avoids the salesman own-orders rule and the purchase-user vendor-only rule.
  - `stock.group_stock_user` carries write rights on pickings, moves and quants. A strictly read-only stock group was not found.
  - Calling `action_replenish` needs the rights of whatever it touches. That set is **UNVERIFIED**.
  - **WF-01's existing bot groups are not changed by this pack.**

---

## R2-O11. Odoo 20 JSON-2 doc: differences that affect these items — **PARTIAL** (doc summaries, not verbatim)

Both [DOC] and [DOC20] were read on 2026-11-20 (HTTP 200).

| Topic | 19.0 vs 20.0 |
|---|---|
| URL shape, headers, body, error object, status codes, Custom-plan-only availability | **No difference found** |
| Transactions (one call = one transaction) | Same meaning, wording differs |
| API keys | Both: maximum three months. 20.0 adds that expiry is checked against the user's role limits. In 19.0 the same rule appears in the programmatic `generate()` text (see `odoo-19.md` §0) |
| Aggregation (`read_group` / `formatted_read_group`), `fields_get`, webhooks, rate limits | **Not mentioned on either page.** Webhooks appear only as a sidebar link |
| Deprecations | 20.0: XML-RPC `db` service listed as removed in "Odoo 20 (fall 2026)". `common` / `object` services scheduled for removal in Odoo 22. **No effect on JSON-2** |

- **No difference found affects R2-O1…R2-O10.**
- Odoo 20 **source** (field names, decorators) was **not** checked. That is **UNVERIFIED** (see list).

---

## UNVERIFIED (Odoo, R2)

1. Live behaviour of everything above. No Custom-plan Odoo 19 instance is available (gate L1). Partly **OBSERVED (live, 2026-11-30, self-hosted CE 19 db `verzo`)**: see "LIVE probes L11 / L12" below. Gate tests L11 and L12 **passed** on 2026-11-30: see "Gate run L11 / L12" at the end.
2. The technical field name and selection keys of 3-way matching's "Should Be Paid", whether it blocks payment registration, and which edition provides `account_3way_match`. The module is absent from `odoo/odoo` 19.0.
3. The verbatim wording of the doc pages [DOC-BILLS], [DOC-AUTO], [DOC-HOOKS], [DOC20]. Only summaries were read.
4. That JSON-2 `context` keys (`warehouse_id`, `location`, `to_date`, `tz`) produce the scoped quantities and tz-grouped results described, when tested live.
5. The record-level access rule for `mail.message` (custom `_check_access`), and what a non-admin bot can read on chatter.
6. The effective rows a bot sees when it holds several groups with different record rules (for example `purchase.group_purchase_user` together with `account.group_account_readonly` on `account.move`). **OBSERVED (live, 2026-11-30, self-hosted CE 19 db `verzo`)**: see "LIVE probes L11 / L12" below. Single company only.
7. The rights needed to call `stock.warehouse.orderpoint.action_replenish` with a least-privilege bot (it creates POs as SUPERUSER inside, but the orderpoint write needs `stock.group_stock_manager`). **OBSERVED (live, 2026-11-30, self-hosted CE 19 db `verzo`)**: see "LIVE probes L11 / L12" below. `stock.group_stock_manager` is required.
8. Which cron runs `stock.rule._run_scheduler_tasks`, and its default interval. **Answered by R3-F4.**
9. Whether a webhook (`ir.actions.server` `webhook`) fires for writes made through JSON-2 by the bot itself (loop risk).
10. Odoo 20 source differences for the fields and methods in this pack. Only the doc page was compared.
11. `sale.order.line` invoice-status and delivered-quantity compute rules (`_compute_qty_delivered`, `_compute_invoice_status` on lines). Fields are listed; formulas not traced. **Answered by R3-F2.**
12. Rate limits and idempotency (still silent in [DOC] and [DOC20]; carried over from `odoo-19.md`).

---

# R3 (F1–F4): source reads that close the facts gaps in `PLAN-WF02-07.md` §9

Retrieved 2026-11-21. Same pinned commit (`61d8ae93ae5d`), same `GH/<path>#Lx` short form and same verdict meanings as above. Raw files were fetched at that commit and read with line numbers. Nothing here was run against a live Odoo. Each row has its own verdict. A **stored** field is a real database column, so `search_read` can filter and sort on it. A not-stored field is computed when it is read.

**ORM rules used below** (they apply to every row):

| Rule | Source | Verdict |
|---|---|---|
| A plain field (no `compute`, no `related`) is stored: `store: bool = True` is the default | [GH/odoo/orm/fields.py#L278](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields.py#L278) | VERIFIED |
| A `compute` field is **not stored** unless it says `store=True`. A `related` field is **not stored** unless it says `store=True` | [fields.py#L443-L458](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields.py#L443-L458) | VERIFIED |
| `Float` with `digits=<name>`: the column is Postgres `numeric`. The value is rounded to the scale `precision_get(<name>)` on write (`convert_to_column`) and in the cache (`convert_to_cache`) | [GH/odoo/orm/fields_numeric.py#L126-L140](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L126-L140), [#L156-L170](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L156-L170) | VERIFIED |
| `Float` with `min_display_digits` and no `digits`: the code sets `digits = False`. The column is `numeric` "with no fixed precision", and the value is saved "with all significant digits" (code comment). No rounding happens, because `get_digits` returns `False`. `min_display_digits` only sets the minimum number of decimals shown in the UI | [fields_numeric.py#L69-L75](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L69-L75), [#L121-L133](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L121-L133) | VERIFIED |
| `Monetary`: the column is `numeric`. The currency comes from `currency_field`, and the default is `currency_id` when the model has one. The value is rounded with `currency.round(value)` on insert and in the cache | [fields_numeric.py#L185-L197](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L185-L197), [#L223-L228](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L223-L228), [#L243-L264](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L243-L264), [#L267-L281](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/orm/fields_numeric.py#L267-L281) | VERIFIED |
| `res.currency.round(amount)` = `float_round(amount, precision_rounding=self.rounding)`. `rounding` is a `Float` with `digits=(12, 6)` and `default=0.01`. `decimal_places` is a stored compute: `ceil(log10(1/rounding))` when `0 < rounding < 1`, else `0` | [GH/odoo/addons/base/models/res_currency.py#L37-L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L37-L40), [#L163-L168](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L163-L168), [#L216-L223](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/addons/base/models/res_currency.py#L216-L223) | VERIFIED |
| Default precisions are data records with `noupdate="1"`, so a customer database can hold other values: `Product Unit` = 2 digits ([GH/addons/uom/data/uom_data.xml#L2-L8](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/uom/data/uom_data.xml#L2-L8)), `Product Price` = 2 digits ([GH/addons/product/data/product_data.xml#L19-L22](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/product/data/product_data.xml#L19-L22)) | as cited | VERIFIED (defaults); live values UNVERIFIED (R3 #1) |

---

## R3-F1. Vendor bill line and header fields (`account.move.line`, `account.move`) — **VERIFIED (code)**; the rounding inside the tax engine is UNVERIFIED (R3 #2)

### `account.move.line` (file [GH/addons/account/models/account_move_line.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py))

| Field | Definition | Stored | Precision / currency | Source | Verdict |
|---|---|---|---|---|---|
| `quantity` | `Float('Quantity')`, `compute='_compute_quantity'`, `readonly=False`, `precompute=True`. The compute sets `quantity or 1` when `display_type == 'product'`, else `False` | yes (`store=True`) | `digits='Product Unit'`: rounded to that precision (default 2) | [#L384-L390](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L384-L390), [#L900-L906](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L900-L906) | VERIFIED |
| `price_unit` | `Float('Unit Price')`, `compute='_compute_price_unit'`, `readonly=False`, `precompute=True`. The compute depends on `product_id`, `product_uom_id`. It skips lines with no product, section/note lines and `is_imported` lines; otherwise it uses `product_id._get_tax_included_unit_price(company, move.currency_id, move.date, 'purchase' for purchase documents, fiscal_position, product_uom)` | yes (`store=True`) | `min_display_digits='Product Price'` and **no `digits`**: a `numeric` column with no fixed scale, **not rounded** by the ORM (rule above) | [#L400-L404](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L400-L404), [#L937-L955](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L937-L955) | VERIFIED |
| `price_subtotal` | `Monetary('Subtotal')`, `compute='_compute_totals'`, `currency_field='currency_id'`. Depends on `quantity`, `discount`, `price_unit`, `tax_ids`, `currency_id`, `amount_currency`. Lines whose `display_type` is not `product`, `cogs`, `non_deductible_product` or `non_deductible_product_total` (or that have no move) get `False`. Otherwise the value is `tax_details['total_excluded_currency']`, taken after `AccountTax._add_tax_details_in_base_line` and `_round_base_lines_tax_details` | yes (`store=True`) | Rounded with `currency_id.round` (the line currency, below) | [#L405-L409](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L405-L409), [#L918-L935](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L918-L935) | VERIFIED; the rounding inside `_round_base_lines_tax_details` is UNVERIFIED (R3 #2) |
| `currency_id` | `Many2one('res.currency')`, `required=True`, `compute='_compute_currency_id'`, `readonly=False`, `precompute=True`. For invoice/bill moves (`is_invoice(include_receipts=True)`) it equals `move_id.currency_id`. `cogs` lines use the company currency | yes (`store=True`) | — | [#L147-L152](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L147-L152), [#L542-L550](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L542-L550) | VERIFIED |
| `product_id` | `Many2one('product.product')`, `inverse='_inverse_product_id'`, `ondelete='restrict'`, `check_company=True`, `index=True`. Not a compute and not related | yes (plain field) | — | [#L368-L375](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L368-L375) | VERIFIED |
| `product_uom_id` | `Many2one('uom.uom', 'Unit')`, `compute='_compute_product_uom_id'`, `readonly=False`, `precompute=True`, `ondelete='restrict'`. The compute runs only while `parent_state == 'draft'`. On purchase documents it is the vendor's `seller_ids` UoM, falling back to `product_id.uom_id` | yes (`store=True`) | — | [#L377-L383](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L377-L383), [#L890-L898](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L890-L898) | VERIFIED |
| `display_type` | `Selection`, `required=True`, `compute='_compute_display_type'`, `readonly=False`, `precompute=True`. Keys: `product`, `cogs`, `tax`, `discount`, `rounding`, `payment_term`, `line_section`, `line_subsection`, `line_note`, `epd`, `non_deductible_product_total`, `non_deductible_product`, `non_deductible_tax` | yes (`store=True`) | — | [#L334-L351](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L334-L351) | VERIFIED |
| `parent_state` | `Selection(related='move_id.state', store=True)`. Use it to filter lines by bill state without reading the header | yes | — | [#L69](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move_line.py#L69) | VERIFIED |

### `account.move` (file [GH/addons/account/models/account_move.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py))

| Field | Definition | Stored | Precision / currency | Source | Verdict |
|---|---|---|---|---|---|
| `name` | `Char('Number')`, `compute='_compute_name'`, `inverse='_inverse_name'`, `readonly=False`, `copy=False`, `index='trigram'` | yes (`store=True`) | — | [#L109-L115](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L109-L115) | VERIFIED |
| `partner_id` | `Many2one('res.partner')`, `readonly=False`, `inverse='_inverse_partner_id'`, `check_company=True`, `index=True`, `ondelete='restrict'`. Not a compute | yes (plain field) | — | [#L420-L430](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L420-L430) | VERIFIED |
| `currency_id` | `Many2one('res.currency')`, `required=True`, `compute='_compute_currency_id'`, `inverse`, `readonly=False`, `precompute=True`. The compute takes the first that is set: `statement_line_id.foreign_currency_id`, `journal_id.currency_id`, the current `currency_id`, the company currency | yes (`store=True`) | — | [#L526-L532](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L526-L532), [#L1119-L1128](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L1119-L1128) | VERIFIED |
| `invoice_date` | `Date('Invoice/Bill Date')`, `index=True`, `copy=False`. A plain `Date`, no time zone | yes (plain field) | — | [#L375-L379](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L375-L379) | VERIFIED |
| `amount_untaxed` | `Monetary('Untaxed Amount')`, `compute='_compute_amount'`, `readonly=True`. There is no `currency_field`, so it is `currency_id` (the document currency). For invoices and bills: `direction_sign * Σ line.amount_currency` over lines whose `display_type` is `product`, `rounding` (without `tax_repartition_line_id`), `non_deductible_product` or `non_deductible_product_total`. **It sums `amount_currency`, not `price_subtotal`**, and it includes cash-rounding lines | yes (`store=True`) | Rounded with `currency_id.round` | [#L551-L555](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L551-L555), [#L1169-L1230](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L1169-L1230) | VERIFIED |
| `direction_sign` | Not-stored compute: `1` for `entry` or outbound types, else `-1` | no | — | [#L547-L550](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L547-L550), [#L1161-L1167](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L1161-L1167) | VERIFIED |
| `amount_untaxed_signed` | `Monetary`, `currency_field='company_currency_id'`, `= -Σ line.balance` over the same lines (company currency) | yes (`store=True`) | Rounded with the company currency | [#L569-L573](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L569-L573), [#L1233](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/account/models/account_move.py#L1233) | VERIFIED |

**For WF-02's SQL comparison** (this follows from the rows above): `quantity` arrives rounded to `Product Unit`, and `price_subtotal`/`amount_untaxed` arrive rounded to the currency's `rounding`. `price_unit` arrives **unrounded**. So `quantity × price_unit` can differ from `price_subtotal` by less than one rounding step, before discounts and taxes. The tolerance check must compare against `price_subtotal` as Odoo stored it, not recompute it. Whether `Σ price_subtotal` equals `amount_untaxed` depends on R3 #2.

---

## R3-F2. Sales orders: `sale.order` header fields; `sale.order.line` delivered and invoice-status rules — **VERIFIED (code)**; this answers R2 UNVERIFIED #11

### `sale.order` (file [GH/addons/sale/models/sale_order.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py))

| Field | Definition | Stored | Source | Verdict |
|---|---|---|---|---|
| `name` | `Char('Order Reference')`, `required=True`, `copy=False`, `index='trigram'`, `default=_('New')`. `create` replaces `'New'` with `ir.sequence.next_by_code('sale.order', sequence_date=…)` | yes (plain field) | [#L55-L59](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L55-L59), [#L1010-L1019](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L1010-L1019) | VERIFIED |
| `partner_id` | `Many2one('res.partner', 'Customer')`, `required=True`, `index=True`, `check_company=True` | yes (plain field) | [#L65-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L65-L70) | VERIFIED |
| `currency_id` | `Many2one('res.currency')`, `compute='_compute_currency_id'`, `precompute=True`, `ondelete='restrict'`: `pricelist_id.currency_id or company_id.currency_id` | yes (`store=True`) | [#L196-L202](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L196-L202), [#L454-L457](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L454-L457) | VERIFIED |
| `amount_untaxed` | `Monetary('Untaxed Amount')`, `compute='_compute_amounts'`, no `currency_field`, so `currency_id`. Depends on `order_line.price_subtotal`, `currency_id`, `company_id`, `payment_term_id`. Value = `tax_totals['base_amount_currency']` from `AccountTax._get_tax_totals_summary` over the lines without `display_type`, plus early-payment-discount base lines | yes (`store=True`); rounded with `currency_id.round` | [#L233](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L233), [#L510-L528](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L510-L528) | VERIFIED |
| `date_order` | `Datetime('Order Date')`, `required=True`, `copy=False`, `default=fields.Datetime.now`. Help text: "Creation date of draft/sent orders, Confirmation date of confirmed orders." A `Datetime` is UTC on the wire (R2-O7) | yes (plain field) | [#L93-L97](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L93-L97) | VERIFIED |

### `sale.order.line`: delivered quantity (file [GH/addons/sale/models/sale_order_line.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py), `sale_stock` override [GH/addons/sale_stock/models/sale_order_line.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py))

| Fact | Source | Verdict |
|---|---|---|
| `qty_delivered_method` is a stored compute (`store=True`, `precompute=True`) with `manual` and `analytic` in `sale`. `sale_stock` adds `stock_move` | [sale#L217-L229](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L217-L229), [sale_stock#L15](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L15) | VERIFIED |
| In `sale`: `analytic` when `is_expense`, else `manual`. In `sale_stock`: `stock_move` when `not is_expense` and `product_id.type == 'consu'` | [sale#L883-L895](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L883-L895), [sale_stock#L183-L193](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L183-L193) | VERIFIED |
| `qty_delivered` is `Float`, `digits='Product Unit'`, `compute='_compute_qty_delivered'`, `store=True`, `readonly=False`, `copy=False`. The compute writes the computed value only when the line is in the computed set or `qty_delivered` is empty, so `manual` lines keep the value a user typed | [sale#L230-L235](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L230-L235), [sale#L899-L914](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L899-L914) | VERIFIED |
| `analytic`: the sum of `account.analytic.line.unit_amount` (with `amount <= 0`) per SO line, converted to the line UoM with `HALF-UP` | [sale#L928-L935](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L928-L935), [sale#L951-L982](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L951-L982) | VERIFIED |
| `stock_move` (`sale_stock`): depends on `move_ids.state`, `move_ids.location_dest_usage`, `move_ids.quantity`, `move_ids.product_uom`. Value = Σ `quantity` of outgoing moves in state `done`, minus Σ `quantity` of done incoming return moves. Each is converted from `move.product_uom` to the line's `product_uom_id` with `HALF-UP`. Outgoing/incoming split: `_get_outgoing_incoming_moves` (same product and company, not cancelled, destination usage not `inventory`) | [sale_stock#L195-L220](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L195-L220), [sale_stock#L329-L370](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L329-L370) | VERIFIED |

### `sale.order.line`: invoiced quantity, quantity to invoice, invoice status

| Fact | Source | Verdict |
|---|---|---|
| `qty_invoiced` (stored compute, `digits='Product Unit'`): over `invoice_lines` whose move is not `cancel` (or `payment_state == 'invoicing_legacy'`), `+quantity` for `out_invoice` and `−quantity` for `out_refund`, converted to the line UoM. **Draft invoices count** | [sale#L238-L242](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L238-L242), [sale#L984-L1027](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L984-L1027) | VERIFIED |
| `qty_to_invoice` (stored compute): `0` unless `state == 'sale'` and the line has no `display_type`. When `product_id.invoice_policy == 'order'` it is `product_uom_qty − qty_invoiced`, else `qty_delivered − qty_invoiced`. Combo lines have their own branch | [sale#L247-L251](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L247-L251), [sale#L1056-L1085](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L1056-L1085) | VERIFIED |
| `invoice_status` (stored compute) keys `upselling`, `invoiced`, `to invoice`, `no`. In `sale`, in this order: `no` if `state != 'sale'`; `invoiced` for a down payment with nothing left to invoice; `to invoice` if `qty_to_invoice` is not zero at `Product Unit` precision; `upselling` if the policy is `order` and `qty_delivered > product_uom_qty`; `invoiced` if `qty_invoiced >= product_uom_qty`; else `no` | [sale#L262-L271](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L262-L271), [sale#L1087-L1116](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order_line.py#L1087-L1116) | VERIFIED |
| `sale_stock` override: after `super()`, a `no` line becomes `invoiced` when `state == 'sale'`, the product type is `consu`/`product`, the policy is `delivery`, all `move_ids` are `done`/`cancel` with at least one `done`, and `qty_delivered` is not zero | [sale_stock#L221-L246](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L221-L246) | VERIFIED |
| Other modules that override `_compute_qty_delivered_method` / `_prepare_qty_delivered` (for example `sale_timesheet`, `sale_mrp` kits) were **not read** | — | UNVERIFIED (R3 #3) |

---

## R3-F3. `product_id` on stock models, `picking_type_id` on `stock.picking` — **VERIFIED (code)**

| Model.field | Definition | Stored | Source | Verdict |
|---|---|---|---|---|
| `stock.quant.product_id` | `Many2one('product.product')`, `required=True`, `index=True`, `ondelete='restrict'`, `check_company=True`. Plain field | yes | [GH/addons/stock/models/stock_quant.py#L45-L48](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L45-L48) | VERIFIED |
| `stock.quant.product_uom_id` | `related='product_id.uom_id'`, `readonly=True`. **Not stored.** Quant quantities are in the product's default UoM | no | [stock_quant.py#L52-L54](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_quant.py#L52-L54) | VERIFIED |
| `stock.move.product_id` | `Many2one('product.product')`, `required=True`, `index=True`, `check_company=True`, `domain="[('type', '=', 'consu')]"`. Plain field | yes | [GH/addons/stock/models/stock_move.py#L39-L42](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L39-L42) | VERIFIED |
| `stock.move.line.product_id` | `Many2one('product.product')`, `index=True`, `check_company=True`, `ondelete="cascade"`, `domain="[('type', '!=', 'service')]"`. Plain field. **Not `required` at field level** | yes | [GH/addons/stock/models/stock_move_line.py#L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move_line.py#L31) | VERIFIED |
| `stock.picking.picking_type_id` | `Many2one('stock.picking.type', 'Operation Type')`, `required=True`, `index=True`, `tracking=True`, default `_default_picking_type_id`. Plain field, so `search_read` can filter on `picking_type_id in ids` | yes | [GH/addons/stock/models/stock_picking.py#L619-L622](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L619-L622) | VERIFIED |

---

## R3-F4. Orderpoint location fields and the scheduler cron — **VERIFIED (code)**; this answers R2 UNVERIFIED #8

### `stock.warehouse.orderpoint` (file [GH/addons/stock/models/stock_orderpoint.py](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py))

| Field | Definition | Stored | Source | Verdict |
|---|---|---|---|---|
| `product_id` | `Many2one('product.product')`, `required=True`, `index=True`, `check_company=True`, `ondelete='cascade'`. The default domain is `is_storable = True`. Plain field | yes | [#L46-L51](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L46-L51) | VERIFIED |
| `warehouse_id` | `Many2one('stock.warehouse')`, `required=True`, `index=True`, `compute='_compute_warehouse_id'`, `readonly=False`, `precompute=True`. Depends on `location_id`, `company_id`: `location_id.warehouse_id`, else the company's first warehouse | yes (`store=True`) | [#L37-L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L37-L40), [#L261-L271](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L261-L271) | VERIFIED |
| `location_id` | `Many2one('stock.location')`, `required=True`, `index=True`, `compute='_compute_location_id'`, `readonly=False`, `precompute=True`. Depends on `warehouse_id`, `company_id`: `warehouse.lot_stock_id` | yes (`store=True`) | [#L41-L44](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L41-L44), [#L273-L282](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L273-L282) | VERIFIED |
| `company_id` | `Many2one('res.company')`, `required=True`, `index=True`, `default=self.env.company`. Plain field | yes | [#L68-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_orderpoint.py#L68-L70) | VERIFIED |

### Scheduler cron

| Fact | Source | Verdict |
|---|---|---|
| Cron record `stock.ir_cron_scheduler_action` (`model="ir.cron"`, `forcecreate="True"`), name "Procurement: run scheduler", on `model_stock_rule`. Code: `model.run_scheduler(True)`. `active` True, `user_id` = `base.user_root`, **`interval_number` 1, `interval_type` `days`** | [GH/addons/stock/data/stock_sequence_data.xml#L45-L57](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/data/stock_sequence_data.xml#L45-L57) | VERIFIED |
| The record sits in `<data noupdate="1">`, so a customer can change the interval or deactivate it, and module upgrades keep that change | [stock_sequence_data.xml#L3](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/data/stock_sequence_data.xml#L3) | VERIFIED (live value: R3 #4) |
| The file is loaded by the `stock` manifest `data` list | [GH/addons/stock/__manifest__.py#L27](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/__manifest__.py#L27) | VERIFIED |
| `stock.rule.run_scheduler(use_new_cursor, company_id)` (`@api.model`) calls `_run_scheduler_tasks`. That method: searches orderpoints with `trigger = 'auto'` and an active product (`_get_orderpoint_domain`), recomputes `qty_to_order_computed` and the deadline as sudo, calls `_procure_orderpoint_confirm(raise_user_error=False)`, then reserves confirmed moves, then runs `stock.quant._quant_tasks()` | [GH/addons/stock/models/stock_rule.py#L694-L727](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L694-L727), [#L735-L752](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L735-L752) | VERIFIED |
| The UI menu "stock.menu_procurement_compute" runs the same cron action, for `base.group_no_one` | [GH/addons/stock/views/stock_rule_views.xml#L119-L121](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/views/stock_rule_views.xml#L119-L121) | VERIFIED |
| JSON-2 callability (name rule from R2-O7): `run_scheduler` is public, so it can be called by name. `_run_scheduler_tasks` and `_procure_orderpoint_confirm` start with `_`, so they cannot. WF-06 does not need either. The rights needed to call `run_scheduler` were not traced | rule: R2-O7; names: [stock_rule.py#L695](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L695), [#L736](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_rule.py#L736) | PARTIAL (rights: R3 #5) |

**Effect on WF-06:** with the shipped defaults, `auto` orderpoints are procured once a day by the root user. A `manual` orderpoint is left to `action_replenish` (R2-O8). The time of day is the cron's `nextcall`, which this data file does not set.

---

## UNVERIFIED (Odoo, R3)

1. The live `decimal.precision` values for `Product Unit` and `Product Price`, and the `rounding` of the customer's currencies. The data is `noupdate`, so a customer can change it. **Covered by L11** (read `decimal.precision` and `res.currency.rounding`; whether the read bot may read `decimal.precision` is also part of L11). **OBSERVED (live, 2026-11-30, self-hosted CE 19 db `verzo`)**: see "LIVE probes L11 / L12" below. Fresh DB: Product Unit 2, Product Price 2; read bot gets 403.
2. How `account.tax._round_base_lines_tax_details` rounds (per line or global, `tax_calculation_rounding_method`), and therefore whether `Σ price_subtotal` equals `amount_untaxed` on a bill. `account_tax.py` was not read. **Covered by L11** (compare on a real bill).
3. `qty_delivered` rules added by modules other than `sale` / `sale_stock` (for example `sale_timesheet`, `sale_mrp` kits). **Covered by L11** (check `fields_get` and installed modules on the customer DB).
4. The live interval, `active` flag and `nextcall` of `stock.ir_cron_scheduler_action` on the customer DB. **Covered by L12**.
5. The rights needed to call `stock.rule.run_scheduler` through JSON-2 with a least-privilege bot. WF-06 does not call it. **Covered by L12** if it is ever needed.


---

## LIVE probes L11 / L12 — OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, local db `verzo`)

These are raw JSON-2 probes from the first sandbox. The gate tests `live_l11_odoo_ops_reads` and `live_l12_odoo_action_replenish` came later and passed: see "Gate run L11 / L12" at the end. Each block shows the exact request and response; keys are redacted. Odoo returns datetimes in UTC.

Setup (from [SANDBOX.md §1b](../SANDBOX.md)): `odoo:19` image `sha256:c30b26d599d06c2fe9ce5c215725f034ad7636326b4f9ce2469eabb5e59ea1a3`, `postgres:18-alpine`, apps `purchase stock account sale` (auto-installed: `rpc purchase_stock sale_stock`), `--without-demo`. Company 1 (USD) with `po_double_validation=two_step`, amount 0. Test data was created by an `odoo shell` script as superuser (OdooBot): vendors [8, 9], customer 10, storable products [1, 2, 3] (`is_storable`), RFQ 1 (draft, 2 lines), PO 2 (receipt 1 validated 6/10 with backorder [2], bill 1 posted), quants on location 5, orderpoints 1 (product 3, has a vendor price) and 2 (product 2, no vendor), SO 1 (delivery 3 done, invoice 2 posted).

Bots (all `base.group_user`, company 1 only, never `purchase.group_purchase_manager`):

| Bot | Groups as Odoo labels them (`full_name [xmlid]`) |
|---|---|
| `verzo-read-bot` | `Purchase / User [purchase.group_purchase_user]`, `Show Accounting Features - Readonly [account.group_account_readonly]`, `Inventory / User [stock.group_stock_user]`, `Role / User [base.group_user]` |
| `verzo-write-bot` | `Purchase / User`, `Inventory / User`, `Role / User`; **plus `Inventory / Administrator [stock.group_stock_manager]`**, added after L12 probe 1 failed naming that group |

### L11 — read bot reads every R2-O1..O8 model: **OBSERVED, all HTTP 200**

Every `search_read` below returned 200 with rows for `verzo-read-bot`. This answers R2 UNVERIFIED #6 for this group set and these records (single company): with `purchase.group_purchase_user` + `account.group_account_readonly` + `stock.group_stock_user`, the bot saw the PO, its receipt and backorder, the vendor bill **and** the customer invoice, the SO and its delivery, quants, done move lines, orderpoints and vendor prices. It does not prove behaviour with multi-company record rules.

- Many2one shape: `[id, "display_name"]` (e.g. `"product_id": [1, "Verzo Maize 50kg"]`).
- Datetimes: whole seconds in JSON (`"write_date": "2026-11-29 19:32:46"`). The ORM in `odoo shell` holds microseconds (`2026-11-29 19:32:42.157477`), so storage keeps sub-second digits; JSON-2 drops them.
- **Q1 (b21-wf02):** `product.product` `search_read` with `fields: ["purchase_method"]` returns the template value (`"receive"`); delegation works over JSON-2. Default for new storable products in this DB: `receive`.
- `qty_invoiced` counted the **draft** bill (6.0 before posting), as R2-O2 says.
- `decimal.precision` is **not** readable by the read bot (HTTP 403, needs `Role / Administrator`). Values read as admin in `odoo shell`: `Product Unit` 2, `Product Price` 2, `Discount` 2, `Payment Terms` 6. (Answers R3 UNVERIFIED #1 for a fresh DB; customers can change it.)

**Q6 (b21-wf02): does a receipt or a bill change `purchase.order.write_date`?** Observed in `odoo shell` (superuser), one committed transaction per step, PO 2:

| Step | PO `write_date` | line `write_date` | state | `qty_received` | `qty_invoiced` |
|---|---|---|---|---|---|
| created | 2026-11-29 19:32:42.157477 | 2026-11-29 19:32:42.157477 | draft | 0.0 | 0.0 |
| confirmed (admin = purchase manager) | 2026-11-29 19:32:43.401296 | 2026-11-29 19:32:42.157477 | purchase | 0.0 | 0.0 |
| receipt 6/10 validated with backorder | 2026-11-29 19:32:44.704711 | 2026-11-29 19:32:44.704711 | purchase | 6.0 | 0.0 |
| draft bill created | 2026-11-29 19:32:46.032614 | 2026-11-29 19:32:46.032614 | purchase | 6.0 | 6.0 |
| bill posted | 2026-11-29 19:32:46.032614 | 2026-11-29 19:32:46.032614 | purchase | 6.0 | 6.0 |

So: confirming, validating a receipt and **creating** a bill each moved the PO `write_date`; **posting** the bill did not change PO or line `write_date`.

**L11 purchase.order search_read**

```text
POST /json/2/purchase.order/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [2, 1]]], "fields": ["name", "state", "invoice_status", "invoice_ids", "picking_ids", "receipt_status", "write_date"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 2,
  "name": "P00002",
  "state": "purchase",
  "invoice_status": "invoiced",
  "invoice_ids": [
   1
  ],
  "picking_ids": [
   2,
   1
  ],
  "receipt_status": "partial",
  "write_date": "2026-11-29 19:32:46"
 },
 {
  "id": 1,
  "name": "P00001",
  "state": "draft",
  "invoice_status": "no",
  "invoice_ids": [],
  "picking_ids": [],
  "receipt_status": false,
  "write_date": "2026-11-29 19:32:40"
 }
]
```

**L11 purchase.order.line search_read**

```text
POST /json/2/purchase.order.line/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["order_id", "=", 2]], "fields": ["product_id", "product_qty", "qty_received", "qty_invoiced", "qty_to_invoice", "invoice_lines", "move_ids", "write_date"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 3,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "product_qty": 10.0,
  "qty_received": 6.0,
  "qty_invoiced": 6.0,
  "qty_to_invoice": 0.0,
  "invoice_lines": [
   1
  ],
  "move_ids": [
   1,
   2
  ],
  "write_date": "2026-11-29 19:32:46"
 }
]
```

**L11 product.product search_read**

```text
POST /json/2/product.product/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [1, 2, 3]]], "fields": ["purchase_method", "product_tmpl_id", "uom_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 3,
  "purchase_method": "receive",
  "product_tmpl_id": [
   3,
   "Verzo Fertilizer 10kg"
  ],
  "uom_id": [
   1,
   "Units"
  ]
 },
 {
  "id": 2,
  "purchase_method": "receive",
  "product_tmpl_id": [
   2,
   "Verzo Beans 25kg"
  ],
  "uom_id": [
   1,
   "Units"
  ]
 },
 {
  "id": 1,
  "purchase_method": "receive",
  "product_tmpl_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "uom_id": [
   1,
   "Units"
  ]
 }
]
```

**L11 stock.picking search_read**

```text
POST /json/2/stock.picking/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [1, 3, 2]]], "fields": ["state", "date_done", "backorder_id", "return_id", "picking_type_id", "sale_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 3,
  "state": "done",
  "date_done": "2026-11-29 19:32:49",
  "backorder_id": false,
  "return_id": false,
  "picking_type_id": [
   2,
   "My Company: Delivery Orders"
  ],
  "sale_id": [
   1,
   "S00001"
  ]
 },
 {
  "id": 2,
  "state": "assigned",
  "date_done": false,
  "backorder_id": [
   1,
   "WH/IN/00001"
  ],
  "return_id": false,
  "picking_type_id": [
   1,
   "My Company: Receipts"
  ],
  "sale_id": false
 },
 {
  "id": 1,
  "state": "done",
  "date_done": "2026-11-29 19:32:44",
  "backorder_id": false,
  "return_id": false,
  "picking_type_id": [
   1,
   "My Company: Receipts"
  ],
  "sale_id": false
 }
]
```

**L11 stock.picking.type search_read**

```text
POST /json/2/stock.picking.type/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [], "fields": ["code", "name", "warehouse_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 2,
  "code": "outgoing",
  "name": "Delivery Orders",
  "warehouse_id": [
   1,
   "My Company"
  ]
 },
 {
  "id": 1,
  "code": "incoming",
  "name": "Receipts",
  "warehouse_id": [
   1,
   "My Company"
  ]
 }
]
```

**L11 stock.move search_read**

```text
POST /json/2/stock.move/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["picking_id", "=", 1]], "fields": ["purchase_line_id", "product_id", "quantity", "product_uom", "state"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 1,
  "purchase_line_id": [
   3,
   "Verzo Maize 50kg"
  ],
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "quantity": 6.0,
  "product_uom": [
   1,
   "Units"
  ],
  "state": "done"
 }
]
```

**L11 account.move search_read**

```text
POST /json/2/account.move/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [1, 2]]], "fields": ["name", "move_type", "state", "payment_state", "partner_id", "currency_id", "invoice_date", "amount_untaxed"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 2,
  "name": "INV/2026/00001",
  "move_type": "out_invoice",
  "state": "posted",
  "payment_state": "not_paid",
  "partner_id": [
   10,
   "Verzo Customer"
  ],
  "currency_id": [
   1,
   "USD"
  ],
  "invoice_date": "2026-11-29",
  "amount_untaxed": 255.0
 },
 {
  "id": 1,
  "name": "BILL/2026/11/0001",
  "move_type": "in_invoice",
  "state": "posted",
  "payment_state": "not_paid",
  "partner_id": [
   9,
   "Verzo Vendor Two"
  ],
  "currency_id": [
   1,
   "USD"
  ],
  "invoice_date": "2026-11-29",
  "amount_untaxed": 144.0
 }
]
```

**L11 account.move.line search_read**

```text
POST /json/2/account.move.line/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["move_id", "=", 1], ["display_type", "=", "product"]], "fields": ["purchase_line_id", "quantity", "price_unit", "price_subtotal", "product_id", "product_uom_id", "display_type"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 1,
  "purchase_line_id": [
   3,
   "Verzo Maize 50kg"
  ],
  "quantity": 6.0,
  "price_unit": 24.0,
  "price_subtotal": 144.0,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "product_uom_id": [
   1,
   "Units"
  ],
  "display_type": "product"
 }
]
```

**L11 stock.quant search_read**

```text
POST /json/2/stock.quant/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["location_id", "=", 5]], "fields": ["product_id", "location_id", "quantity", "reserved_quantity", "available_quantity", "in_date"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 4,
  "product_id": [
   2,
   "Verzo Beans 25kg"
  ],
  "location_id": [
   5,
   "WH/Stock"
  ],
  "quantity": 15.0,
  "reserved_quantity": 0.0,
  "available_quantity": 15.0,
  "in_date": "2026-11-29 19:32:48"
 },
 {
  "id": 2,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "location_id": [
   5,
   "WH/Stock"
  ],
  "quantity": 35.0,
  "reserved_quantity": 0.0,
  "available_quantity": 35.0,
  "in_date": "2026-11-29 19:32:44"
 }
]
```

**L11 stock.location search_read**

```text
POST /json/2/stock.location/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 5]], "fields": ["usage", "warehouse_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 5,
  "usage": "internal",
  "warehouse_id": [
   1,
   "My Company"
  ]
 }
]
```

**L11 stock.warehouse search_read**

```text
POST /json/2/stock.warehouse/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 1]], "fields": ["lot_stock_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 1,
  "lot_stock_id": [
   5,
   "WH/Stock"
  ]
 }
]
```

**L11 stock.move.line search_read**

```text
POST /json/2/stock.move.line/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["state", "=", "done"]], "fields": ["date", "state", "is_inventory", "product_id", "location_id", "location_dest_id", "quantity"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 5,
  "date": "2026-11-29 19:32:49",
  "state": "done",
  "is_inventory": false,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "location_id": [
   5,
   "WH/Stock"
  ],
  "location_dest_id": [
   2,
   "Customers"
  ],
  "quantity": 5.0
 },
 {
  "id": 4,
  "date": "2026-11-29 19:32:48",
  "state": "done",
  "is_inventory": true,
  "product_id": [
   2,
   "Verzo Beans 25kg"
  ],
  "location_id": [
   11,
   "Inventory adjustment"
  ],
  "location_dest_id": [
   5,
   "WH/Stock"
  ],
  "quantity": 15.0
 },
 {
  "id": 3,
  "date": "2026-11-29 19:32:48",
  "state": "done",
  "is_inventory": true,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "location_id": [
   11,
   "Inventory adjustment"
  ],
  "location_dest_id": [
   5,
   "WH/Stock"
  ],
  "quantity": 34.0
 },
 {
  "id": 1,
  "date": "2026-11-29 19:32:44",
  "state": "done",
  "is_inventory": false,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "location_id": [
   1,
   "Vendors"
  ],
  "location_dest_id": [
   5,
   "WH/Stock"
  ],
  "quantity": 6.0
 }
]
```

**L11 sale.order search_read**

```text
POST /json/2/sale.order/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 1]], "fields": ["name", "state", "invoice_status", "delivery_status", "effective_date", "partner_id", "currency_id", "amount_untaxed", "date_order"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 1,
  "name": "S00001",
  "state": "sale",
  "invoice_status": "invoiced",
  "delivery_status": "full",
  "effective_date": "2026-11-29 19:32:49",
  "partner_id": [
   10,
   "Verzo Customer"
  ],
  "currency_id": [
   1,
   "USD"
  ],
  "amount_untaxed": 255.0,
  "date_order": "2026-11-29 19:32:49"
 }
]
```

**L11 sale.order.line search_read**

```text
POST /json/2/sale.order.line/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["order_id", "=", 1]], "fields": ["product_id", "qty_delivered", "invoice_status"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 1,
  "product_id": [
   1,
   "Verzo Maize 50kg"
  ],
  "qty_delivered": 5.0,
  "invoice_status": "invoiced"
 }
]
```

**L11 stock.warehouse.orderpoint search_read**

```text
POST /json/2/stock.warehouse.orderpoint/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [1, 2]]], "fields": ["trigger", "product_min_qty", "product_max_qty", "qty_forecast", "qty_to_order", "supplier_id", "route_id"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 2,
  "trigger": "manual",
  "product_min_qty": 100.0,
  "product_max_qty": 120.0,
  "qty_forecast": 19.5,
  "qty_to_order": 100.5,
  "supplier_id": false,
  "route_id": false
 },
 {
  "id": 1,
  "trigger": "manual",
  "product_min_qty": 10.0,
  "product_max_qty": 20.0,
  "qty_forecast": 0.0,
  "qty_to_order": 20.0,
  "supplier_id": false,
  "route_id": false
 }
]
```

**L11 product.supplierinfo search_read**

```text
POST /json/2/product.supplierinfo/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [], "fields": ["partner_id", "min_qty", "price", "currency_id", "date_start", "date_end", "delay"], "limit": 5, "order": "id desc"}
--> HTTP 200
[
 {
  "id": 2,
  "partner_id": [
   9,
   "Verzo Vendor Two"
  ],
  "min_qty": 1.0,
  "price": 24.0,
  "currency_id": [
   1,
   "USD"
  ],
  "date_start": false,
  "date_end": false,
  "delay": 0
 },
 {
  "id": 1,
  "partner_id": [
   8,
   "Verzo Vendor One"
  ],
  "min_qty": 1.0,
  "price": 11.0,
  "currency_id": [
   1,
   "USD"
  ],
  "date_start": false,
  "date_end": false,
  "delay": 3
 }
]
```

**L11 product.template search_read**

```text
POST /json/2/product.template/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "in", [3, 2, 1]]], "fields": ["purchase_method"], "limit": 5}
--> HTTP 200
[
 {
  "id": 2,
  "purchase_method": "receive"
 },
 {
  "id": 3,
  "purchase_method": "receive"
 },
 {
  "id": 1,
  "purchase_method": "receive"
 }
]
```


### L12 — `action_replenish` with the write bot: **OBSERVED**

1. **Rights.** With `Purchase / User` + `Inventory / User` only, the call fails (403) and names the group. The read bot fails the same way. This answers R2 UNVERIFIED #7: the least-privilege write bot needs **`stock.group_stock_manager` (Inventory / Administrator)**. ACL rows read in `odoo shell`: `stock.warehouse.orderpoint` write/create only for `stock.group_stock_manager`; read for `sales_team.group_sale_salesman`, `purchase.group_purchase_user`, `purchase.group_purchase_manager`, `stock.group_stock_user`.
2. **Group change needed a server restart here.** After adding the group from a separate `odoo shell` process, the running server still answered 403 until `docker restart verzo-odoo`. Cause not investigated.
3. **Success shape.** HTTP 200 with an `ir.actions.client` `display_notification` whose `params.links[0].label` is the RFQ name (`P00011`) and `url` `/odoo/action-purchase.action_rfq_form/11`. The RFQ is `draft`, `origin` `OP/00001`, `create_uid` OdooBot (1), vendor from `product.supplierinfo`. Product 3 had no explicit route; the `Buy` route (id 4) exists in the DB.
4. **Orderpoint removal.** Orderpoint 1 (trigger `manual`, created by OdooBot) no longer existed after the call (later calls on it: 404 "Record does not exist or has been deleted"). Orderpoint 3 (trigger `manual`, created by the write bot) still existed after its call, `qty_to_order` 0. Why one was removed: source not read (UNVERIFIED).
5. **Merge.** A second replenish for the same product and vendor while `P00011` was still draft added a **new line** (qty 25) to `P00011`; it did not create a new RFQ and did not change the existing line (qty 20).
6. **Second rule on the same product/location** is refused: 422 `ValidationError` "A replenishment rule already exists for this product on this location."
7. **No-rule shape (ProcurementException path).** Orderpoint 2 (no vendor) → HTTP **500** `odoo.exceptions.RedirectWarning`, message `No rule has been found to replenish "Verzo Beans 25kg" in "WH/Stock".`, `arguments[1]` an `ir.actions.act_window` to the product form. It returned this both before and after the write bot got `stock.group_stock_manager`.

Before the group was added:

**L12 read bot calls action_replenish (expect refusal?)**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [1]}
--> HTTP 403
{
 "name": "odoo.exceptions.AccessError",
 "message": "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary.",
 "arguments": [
  "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary."
 ],
 "context": {},
 "debug": "Contact your administrator to request access if necessary."
}
```

**L12 write bot action_replenish #1**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [1]}
--> HTTP 403
{
 "name": "odoo.exceptions.AccessError",
 "message": "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary.",
 "arguments": [
  "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary."
 ],
 "context": {},
 "debug": "Contact your administrator to request access if necessary."
}
```

**L12 raise min/max to force a second need**

```text
POST /json/2/stock.warehouse.orderpoint/write  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [1], "vals": {"product_min_qty": 30, "product_max_qty": 45}}
--> HTTP 403
{
 "name": "odoo.exceptions.AccessError",
 "message": "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary.",
 "arguments": [
  "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary."
 ],
 "context": {},
 "debug": "Contact your administrator to request access if necessary."
}
```

**L12 write bot action_replenish #2 (merge?)**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [1]}
--> HTTP 403
{
 "name": "odoo.exceptions.AccessError",
 "message": "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary.",
 "arguments": [
  "You are not allowed to modify 'Minimum Inventory Rule' (stock.warehouse.orderpoint) records.\n\nThis operation is allowed for the following groups:\n\t- Inventory/Administrator\n\nContact your administrator to request access if necessary."
 ],
 "context": {},
 "debug": "Contact your administrator to request access if necessary."
}
```

**L12 action_replenish with no vendor (ProcurementException shape)**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [2]}
--> HTTP 500
{
 "name": "odoo.exceptions.RedirectWarning",
 "message": "No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\nVerify the routes configuration on the product.\n{'name': 'Verzo Beans 25kg', 'type': 'ir.actions.act_window', 'res_model': 'product.product', 'res_id': 2, 'views': [(511, 'form')]}\nEdit Product\nNone",
 "arguments": [
  "No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\nVerify the routes configuration on the product.",
  {
   "name": "Verzo Beans 25kg",
   "type": "ir.actions.act_window",
   "res_model": "product.product",
   "res_id": 2,
   "views": [
    [
     511,
     "form"
    ]
   ]
  },
  "Edit Product",
  null
 ],
 "context": {},
 "debug": "odoo.exceptions.RedirectWarning: (UserError('No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\\nVerify the routes configuration on the product.'), {'name': 'Verzo Beans 25kg', 'type': 'ir.actions.act_window', 'res_model': 'product.product', 'res_id': 2, 'views': [(511, 'form')]}, 'Edit Product', None)"
}
```


After the group was added and the server restarted:

**L12 write bot action_replenish #1**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [1]}
--> HTTP 200
{
 "type": "ir.actions.client",
 "tag": "display_notification",
 "params": {
  "title": "The following replenishment order has been generated",
  "message": "%s",
  "links": [
   {
    "label": "P00011",
    "url": "/odoo/action-purchase.action_rfq_form/11"
   }
  ],
  "sticky": false,
  "next": {
   "type": "ir.actions.act_window_close"
  }
 }
}
```

**L12 RFQ after #1**

```text
POST /json/2/purchase.order/search_read  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["order_line.product_id", "=", 3]], "fields": ["name", "state", "partner_id", "origin", "create_uid", "user_id", "order_line"], "limit": 5}
--> HTTP 200
[
 {
  "id": 11,
  "name": "P00011",
  "state": "draft",
  "partner_id": [
   8,
   "Verzo Vendor One"
  ],
  "origin": "OP/00001",
  "create_uid": [
   1,
   "OdooBot"
  ],
  "user_id": false,
  "order_line": [
   12
  ]
 }
]
```

**L12 orderpoint after #1**

```text
POST /json/2/stock.warehouse.orderpoint/search_read  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 1]], "fields": ["qty_forecast", "qty_to_order", "product_min_qty", "product_max_qty", "trigger"]}
--> HTTP 200
[]
```

**L12 action_replenish with no vendor (ProcurementException shape)**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [2]}
--> HTTP 500
{
 "name": "odoo.exceptions.RedirectWarning",
 "message": "No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\nVerify the routes configuration on the product.\n{'name': 'Verzo Beans 25kg', 'type': 'ir.actions.act_window', 'res_model': 'product.product', 'res_id': 2, 'views': [(511, 'form')]}\nEdit Product\nNone",
 "arguments": [
  "No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\nVerify the routes configuration on the product.",
  {
   "name": "Verzo Beans 25kg",
   "type": "ir.actions.act_window",
   "res_model": "product.product",
   "res_id": 2,
   "views": [
    [
     511,
     "form"
    ]
   ]
  },
  "Edit Product",
  null
 ],
 "context": {},
 "debug": "odoo.exceptions.RedirectWarning: (UserError('No rule has been found to replenish \"Verzo Beans 25kg\" in \"WH/Stock\".\\nVerify the routes configuration on the product.'), {'name': 'Verzo Beans 25kg', 'type': 'ir.actions.act_window', 'res_model': 'product.product', 'res_id': 2, 'views': [(511, 'form')]}, 'Edit Product', None)"
}
```


**L12 write bot creates new orderpoint (min 30 / max 45)**

```text
POST /json/2/stock.warehouse.orderpoint/create  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"vals_list": [{"product_id": 3, "warehouse_id": 1, "location_id": 5, "product_min_qty": 30, "product_max_qty": 45, "trigger": "manual"}]}
--> HTTP 200
[
 3
]
```

**L12 new orderpoint before replenish**

```text
POST /json/2/stock.warehouse.orderpoint/search_read  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 3]], "fields": ["qty_forecast", "qty_to_order", "trigger"]}
--> HTTP 200
[
 {
  "id": 3,
  "qty_forecast": 20.0,
  "qty_to_order": 25.0,
  "trigger": "manual"
 }
]
```

**L12 action_replenish #2 (merge into draft P00011?)**

```text
POST /json/2/stock.warehouse.orderpoint/action_replenish  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [3]}
--> HTTP 200
{
 "type": "ir.actions.client",
 "tag": "display_notification",
 "params": {
  "title": "The following replenishment order has been generated",
  "message": "%s",
  "links": [
   {
    "label": "P00011",
    "url": "/odoo/action-purchase.action_rfq_form/11"
   }
  ],
  "sticky": false,
  "next": {
   "type": "ir.actions.act_window_close"
  }
 }
}
```

**L12 RFQ lines for product 3 after #2**

```text
POST /json/2/purchase.order.line/search_read  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["product_id", "=", 3]], "fields": ["order_id", "product_qty", "price_unit", "state"]}
--> HTTP 200
[
 {
  "id": 12,
  "order_id": [
   11,
   "P00011"
  ],
  "product_qty": 20.0,
  "price_unit": 11.0,
  "state": "draft"
 },
 {
  "id": 13,
  "order_id": [
   11,
   "P00011"
  ],
  "product_qty": 25.0,
  "price_unit": 11.0,
  "state": "draft"
 }
]
```

**L12 orderpoint after #2 (still there?)**

```text
POST /json/2/stock.warehouse.orderpoint/search_read  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 3]], "fields": ["trigger", "qty_to_order"]}
--> HTTP 200
[
 {
  "id": 3,
  "trigger": "manual",
  "qty_to_order": 0.0
 }
]
```

**L12 auto-trigger orderpoint create**

```text
POST /json/2/stock.warehouse.orderpoint/create  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"vals_list": [{"product_id": 3, "warehouse_id": 1, "location_id": 5, "product_min_qty": 30, "product_max_qty": 45, "trigger": "auto"}]}
--> HTTP 422
{
 "name": "odoo.exceptions.ValidationError",
 "message": "The operation cannot be completed: A replenishment rule already exists for this product on this location.",
 "arguments": [
  "The operation cannot be completed: A replenishment rule already exists for this product on this location."
 ],
 "context": {},
 "debug": "odoo.exceptions.ValidationError: The operation cannot be completed: A replenishment rule already exists for this product on this location."
}
```


### PO double validation in Community 19: **OBSERVED, present and enforced**

`res.company.po_double_validation` is defined by module `purchase` in the Community image (selection `one_step` "Confirm purchase orders in one step" / `two_step` "Get 2 levels of approvals to confirm a purchase order"); Settings fields `po_order_approval` "Purchase Order Approval", `po_double_validation` "Levels of Approvals *", `po_double_validation_amount` "Minimum Amount". Edition check: the DB has no `web_enterprise` module record. A `Purchase / User` that confirms an RFQ gets `to approve`; its `button_approve` returns `{}` and the state stays `to approve`.

**DV write bot (purchase user) creates RFQ**

```text
POST /json/2/purchase.order/create  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"vals_list": [{"partner_id": 8, "order_line": [[0, 0, {"product_id": 1, "product_qty": 1, "price_unit": 1.0}]]}]}
--> HTTP 200
[
 6
]
```

**DV write bot button_confirm**

```text
POST /json/2/purchase.order/button_confirm  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [6]}
--> HTTP 200
true
```

**DV state after confirm (read bot)**

```text
POST /json/2/purchase.order/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 6]], "fields": ["state", "amount_total", "company_id"]}
--> HTTP 200
[
 {
  "id": 6,
  "state": "to approve",
  "amount_total": 1.15,
  "company_id": [
   1,
   "My Company"
  ]
 }
]
```

**DV write bot tries button_approve**

```text
POST /json/2/purchase.order/button_approve  (bot: verzo-write-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"ids": [6]}
--> HTTP 200
{}
```

**DV state after approve attempt**

```text
POST /json/2/purchase.order/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 6]], "fields": ["state"]}
--> HTTP 200
[
 {
  "id": 6,
  "state": "to approve"
 }
]
```

**DV res.company control (read bot)**

```text
POST /json/2/res.company/search_read  (bot: verzo-read-bot; Authorization: bearer [REDACTED]; X-Odoo-Database: verzo)
{"domain": [["id", "=", 1]], "fields": ["po_double_validation", "po_double_validation_amount", "currency_id"]}
--> HTTP 200
[
 {
  "id": 1,
  "po_double_validation": "two_step",
  "po_double_validation_amount": 0.0,
  "currency_id": [
   1,
   "USD"
  ]
 }
]
```


## Gate run L11 / L12 — VERIFIED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, fresh local db `verzo`)

`live_l1_odoo_read`, `live_l11_odoo_ops_reads` and `live_l12_odoo_action_replenish` ran green together (`test result: ok. 3 passed`). Same image digest as the probes (`sha256:c30b26d5…`), `postgres:18-alpine`, apps `purchase stock account sale`, `--without-demo`. Seed: [SANDBOX.md §1b](../SANDBOX.md) step 4 (`docs/integrations/sandbox/odoo_seed.py`). Bots and groups as in the probe table above. Single company only.

**L11 (read bot):** each read below returned HTTP 200 with ≥ 1 row, fields exactly as the code reads them:

| Workflow | Model: fields (domain) |
|---|---|
| WF-02 `wf02_match/read.rs` | `purchase.order`: `name, state, currency_id, write_date, invoice_ids, picking_ids`; `purchase.order.line`: `order_id, display_type, product_id, product_qty, product_uom_id, qty_received, qty_invoiced, price_unit, price_subtotal`; `product.product`: `purchase_method`; `stock.picking`: `name, state, date_done, backorder_id, return_id`; `account.move`: `name, move_type, state, payment_state, currency_id` (`move_type in (in_invoice, in_refund)`); `account.move.line`: `move_id, purchase_line_id, quantity, price_unit, price_subtotal, currency_id, display_type` (`purchase_line_id.order_id = po`); `res.currency`: `name`; change scan `state = purchase, write_date > X` ordered `write_date asc, id asc` |
| WF-05 `wf05_report/read.rs` | `stock.picking.type`: `id` (`code = outgoing`); `stock.picking`: `name, sale_id, date_done, state, write_date` (done, outgoing, date window); `sale.order`: `name, currency_id, amount_untaxed, date_order, state, write_date`; `purchase.order`: `name, currency_id, amount_untaxed, state, write_date` (`state in (draft, sent)`, `write_date` window) |
| WF-04 (B2.2 plan §1) | `product.product`: `uom_id`; `stock.warehouse`: `lot_stock_id`; `stock.location`: `usage, warehouse_id`; `stock.quant`: `product_id, location_id, quantity, in_date`; `stock.move.line`: `date, state, is_inventory, product_id, location_id, location_dest_id, quantity` (`'|'` domain, `date desc`) |
| WF-06 (PLAN WF-06 rows) | `stock.warehouse.orderpoint`: `trigger, product_min_qty, product_max_qty, qty_forecast, qty_to_order, supplier_id, route_id`; `product.supplierinfo`: `partner_id, min_qty, price, currency_id, date_start, date_end, delay` |

- **Q1 VERIFIED:** `product.product` `search_read` `["purchase_method"]` → `[{"id": 1, "purchase_method": "receive"}]`.
- **Q6 VERIFIED (bill create; receipt by the shell probe above):** the seed ran confirm, receipt, bill create and bill post in separate commits ≥ 2 s apart. Read by the read bot afterwards:

```text
=== OBSERVED L11: Q6 timestamps ===
{"bill_create_date": "2026-11-30 04:54:03", "po_date_approve": "2026-11-30 04:53:58",
 "po_write_date": "2026-11-30 04:54:03", "receipt_date_done": "2026-11-30 04:54:00"}
```

  PO `write_date` equals the bill's `create_date`, later than confirm and receipt; the bill was posted ≥ 2 s later and did not move it. A read-only test cannot show the receipt bump on its own (the bill bump hides it); the shell probe table above shows it.
- **`'|'` domain VERIFIED over JSON-2:** `[["state","=","done"],["product_id","=",1],"|",["location_id","in",[5]],["location_dest_id","in",[5]]]` returned 3 rows (receipt Vendors→WH/Stock, inventory adjustment→WH/Stock, delivery WH/Stock→Customers). Counts: `src_in_L` 1, `dest_in_L` 2, `both` 0, `or` 3 = union, so `'|'` is applied as OR (an AND or a dropped operator would give 0 or 1).

**L12 (write bot, `stock.group_stock_manager` included):** orderpoints 1 (product 2) and 2 (product 3), both `trigger: manual`, route Buy, same vendor through `product.supplierinfo` (`supplier_id` on the orderpoint is `false`).

```text
=== OBSERVED L12: action_replenish [1] ===   (HTTP 200)
{"type": "ir.actions.client", "tag": "display_notification",
 "params": {"title": "The following replenishment order has been generated",
            "links": [{"label": "P00003", "url": "/odoo/action-purchase.action_rfq_form/3"}], "message": "%s",
            "next": {"type": "ir.actions.act_window_close"}, "sticky": false}}
purchase.order 3: state "draft", origin "OP/00001", partner [8, "Verzo Vendor A"], create_uid [1, "OdooBot"]
=== OBSERVED L12: action_replenish [2] ===   (HTTP 200, same notification, same P00003)
RFQ 3 lines after merge: [{product [2], product_qty 17.0}, {product [3], product_qty 16.0}]
orderpoints [1, 2] after replenish: []   (manual orderpoints created by OdooBot are deleted)
=== OBSERVED L12: action_replenish [3] (no vendor) ===
{"class": "transient", "code": "odoo.exceptions.RedirectWarning", "http_status": 500,
 "detail": "Odoo is unavailable (HTTP 500). It will be tried again."}
```

- No new draft RFQ on the second call; the merge adds one line.
- The response names the RFQ (`params.links[0].label`, id in the URL); no RFQ id field.
- The no-vendor error is a config error that will not clear by retrying, yet the adapter classes it `transient` ("It will be tried again"). Reported to the parent; adapter unchanged.
- L12 is not re-runnable on the same data: the manual orderpoints are gone after the run. Re-seed first.

---

# R4 (D1–D7): order dispatch facts (WF-08 `wf08_dispatch`)

Retrieved 2026-11-30 from the same pinned commit `61d8ae93ae5d` (short form `GH/<path>#Lx` as above). Source reads only. Nothing here was run live; the live gate is **L17** (below).

## R4-D1. Sales order header: promise date, shipping policy, warehouse, deliveries — **VERIFIED (code)**

| Field | Definition | Source |
|---|---|---|
| `commitment_date` | `Datetime("Delivery Date")`, `copy=False`. Help: "This is the delivery date promised to the customer. If set, the delivery order will be scheduled based on this date rather than product lead times." | [GH/addons/sale/models/sale_order.py#L88-L92](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L88-L92) |
| `expected_date` (`sale_stock` help) | "Delivery date you can promise to the customer, computed from the minimum lead time …" (uses `picking_policy`) | [GH/addons/sale_stock/models/sale_order.py#L52-L55](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L52-L55), [#L111-L113](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L111-L113) |
| `picking_policy` | `direct` ("As soon as possible"), `one` ("When all products are ready"), required, default `direct` | [GH/addons/sale_stock/models/sale_order.py#L21-L26](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L21-L26) |
| `warehouse_id` | `Many2one('stock.warehouse')`, stored compute | [#L27-L30](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L27-L30) |
| `picking_ids` | `One2many('stock.picking','sale_id')` (R2-O6) | [#L31](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L31) |
| `late_availability` | compute with `search`: true when any picking has `products_availability_state == 'late'` | [#L42-L47](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L42-L47), [#L115-L130](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order.py#L115-L130) |
| No "ready for dispatch" field | `sale.order.state` has `draft`, `sent`, `sale`, `cancel` only (R2-O6); `delivery_status` is a stored compute from pickings (R2-O6), not writable. A dispatch status on the order is therefore a **chatter note** (R4-D6), not a field write | R2-O6 |

`sale.order.line` (`sale_stock`) has computed, **not stored** helpers `virtual_available_at_date`, `scheduled_date`, `forecast_expected_date`, `free_qty_today`, `qty_available_today`, `qty_to_deliver` (= `product_uom_qty − qty_delivered`) ([GH/addons/sale_stock/models/sale_order_line.py#L17-L26](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L17-L26), [#L55-L58](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale_stock/models/sale_order_line.py#L55-L58)). WF-08 reads quantities from the delivery's `stock.move` rows instead (R4-D2), because reservation lives there.

## R4-D2. Delivery moves: demand, reserved quantity, forecast — **VERIFIED (code)**; forecast unit and live values UNVERIFIED (L17)

| Field | Definition | Source |
|---|---|---|
| `stock.move.product_uom_qty` | 'Demand', in `product_uom`. Help: "Lowering this quantity does not generate a backorder." | [GH/addons/stock/models/stock_move.py#L58-L65](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L58-L65) |
| `stock.move.product_qty` | Demand in the product's default UoM, stored (R2-O1) | R2-O1 |
| `stock.move.quantity` | Stored compute = Σ move-line `quantity` (R2-O1). On a not-done move this is the **reserved** quantity: `_action_assign` docstring "A stock move is considered reserved once the sum of `reserved_qty` for all its move lines is equal to its `product_qty`. If it is less, the stock move is considered partially available." | [stock_move.py#L171-L172](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L171-L172), [#L2064-L2069](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2064-L2069) |
| `stock.move.state` after reservation | `_recompute_state`: `quantity >= product_uom_qty` → `assigned`; `0 < quantity < product_uom_qty` → `partially_available`; else `waiting`/`confirmed` | [stock_move.py#L2436-L2456](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2436-L2456) |
| `stock.move.picked` | Boolean. Help: "This checkbox is just indicative, it doesn't validate or generate any product moves." `_action_assign` skips picked moves | [stock_move.py#L121-L124](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L121-L124), [#L2083-L2086](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2083-L2086) |
| `forecast_availability`, `forecast_expected_date` | compute **not stored**, `compute_sudo=True` | [stock_move.py#L190-L191](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L190-L191) |
| Forecast for an unreserved outgoing move | for moves in `waiting`, `confirmed`, `partially_available` that consume stock, both values come from `_get_forecast_availability_outgoing` over the warehouse's forecast report; `forecast_expected_date` = the `date` of the incoming move that fills it (latest one when several) | [stock_move.py#L514-L591](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L514-L591), [#L2719-L2741](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2719-L2741) |
| Forecast for an `assigned` move | `forecast_availability` = reserved `quantity` converted to the product UoM, no date | [stock_move.py#L556-L558](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L556-L558) |
| Picking roll-up | `stock.picking.products_availability_state` ∈ `available`, `expected`, `late` (compute with `search`), for `waiting`/`confirmed`/`assigned` outgoing or internal pickings; `late` when a move's `forecast_availability` < `product_qty`, or the latest `forecast_expected_date` is after `scheduled_date` | [GH/addons/stock/models/stock_picking.py#L680-L686](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L680-L686), [#L755-L786](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L755-L786) |
| Free stock | `product.product.free_qty` in a `warehouse_id` context (R2-O5) | R2-O5 |

UNVERIFIED → L17: the unit of `forecast_availability` for an unreserved outgoing move (the forecast report line `quantity`; the code does not convert it); that the read bot can read the two non-stored computes over JSON-2.

## R4-D3. Picking policy and reservation method — **VERIFIED (code)**

| Fact | Source |
|---|---|
| `stock.picking.move_type` `direct` / `one`, stored compute from the picking type (`sale_stock` sets it from `picking_policy`, UNVERIFIED line, see note) | [stock_picking.py#L570-L573](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L570-L573), [#L719-L721](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L719-L721) |
| Picking `state` help: `confirmed` "(a) … 'As soon as possible': no product could be reserved. (b) … 'When all products are ready': not all the products could be reserved"; `assigned` "(a) … at least one product has been reserved. (b) … all product have been reserved" | [stock_picking.py#L574-L587](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L574-L587) |
| `stock.picking.type.reservation_method` `at_confirm` (default), `manual`, `by_date` | [stock_picking.py#L67-L70](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L67-L70) |
| `stock.picking.type.create_backorder` `ask` (default), `always`, `never` — applies "When validating a transfer" | [stock_picking.py#L132-L137](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L132-L137) |

Note: the line where `sale_stock` copies `picking_policy` into the picking's `move_type` was not read (UNVERIFIED, R4 #1). WF-08 reads `move_type` from the picking itself, so it does not depend on it.

## R4-D4. Reserve: `stock.picking.action_assign` — **VERIFIED (code)**

- Public (no `_`, no `@api.private`; rule R2-O7, [GH/odoo/service/model.py#L45-L71](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/odoo/service/model.py#L45-L71)). UI button "Check Availability" ([GH/addons/stock/views/stock_picking_views.xml#L118](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/views/stock_picking_views.xml#L118)).
- Body ([stock_picking.py#L1233-L1246](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1233-L1246)): confirms draft pickings, then calls `_action_assign` on moves not in `draft`/`cancel`/`done`; raises `UserError("Nothing to check the availability for.")` when there are none; returns `True`.
- `_action_assign` only reserves the **missing** part (`product_uom_qty − quantity`) of moves that are not picked and in `confirmed`/`waiting`/`partially_available` ([stock_move.py#L2083-L2096](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2083-L2096)). A repeat call therefore never un-reserves; it may reserve **more** if stock arrived meanwhile.
- Undo: `do_unreserve` (public, [stock_picking.py#L1447-L1448](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1447-L1448)). WF-08 never calls it.

## R4-D5. Split + backorder without shipping: `stock.picking.action_split_transfer` — **VERIFIED (code)**

- Public; shipped as the UI server action "Split" on the transfer form ([GH/addons/stock/views/stock_picking_views.xml#L701-L708](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/views/stock_picking_views.xml#L701-L708): `action = records.action_split_transfer()`).
- Body ([stock_picking.py#L1512-L1523](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1512-L1523)):
  - `UserError` "…: Nothing to split. Fill the quantities you want in a new transfer in the done quantities" when every move has `quantity` 0;
  - `UserError` "…: Nothing to split, all demand is done. For split you need at least one line not fully fulfilled" when every move has `quantity == product_uom_qty`;
  - `UserError` "…: Can't split: quantities done can't be above demand" when any `quantity > product_uom_qty`;
  - otherwise moves not done/cancel with `quantity != 0` are split by `stock.move._create_backorder` (each move with `quantity < product_uom_qty` keeps `quantity` as its new demand; a new move gets the rest, [stock_move.py#L2338-L2352](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2338-L2352), `_split` [#L2384-L2434](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_move.py#L2384-L2434)); moves with `quantity == 0` also go to the backorder;
  - `_create_backorder` copies the picking with `backorder_id = <original>`, moves those moves (and their move lines) to it with `picked = False`, posts "The backorder %s has been created." on the original, and runs `action_assign` on the backorder when its type reserves `at_confirm` ([stock_picking.py#L1619-L1655](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1619-L1655)).
- Nothing is validated: `_action_done` / `button_validate` are not called. The original picking keeps the reserved quantities (the pick list for "ship now"); the backorder is a separate picking (`backorder_id` set, R2-O1).
- **Repeat-safety (derived from the code above):** after a successful split every remaining move on the original has `quantity == product_uom_qty`, so a second call raises the "all demand is done" `UserError`, and JSON-2 discards the call ([DOC], `odoo-19.md` l.40). Unless reservation changed in between (L17 checks the normal case).
- Contrast: `button_validate` marks moves done (ships) and offers the `stock.backorder.confirmation` wizard ([stock_picking.py#L1450-L1510](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1450-L1510), [#L1585-L1597](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/models/stock_picking.py#L1585-L1597)). WF-08 never validates; the warehouse ships in Odoo.

## R4-D6. Order note: `sale.order.message_post` — **VERIFIED (code)**; return shape UNVERIFIED (L17)

- `mail.thread.message_post(self, *, body='', subject=None, message_type='notification', …, subtype_xmlid=None, …, body_is_html=False, **kwargs)`; docstring: "str content will be escaped, Markup for html body"; `self.ensure_one()` ([GH/addons/mail/models/mail_thread.py#L2205-L2253](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_thread.py#L2205-L2253)). Public.
- `sale.order._mail_post_access = "read"` ([GH/addons/sale/models/sale_order.py#L40](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/sale/models/sale_order.py#L40)); the default is `'write'` ([mail_thread.py#L132](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/mail/models/mail_thread.py#L132)). So posting a note needs only read access on the order.
- Not idempotent: each call adds a message. UNVERIFIED → L17: the JSON-2 return value (the new `mail.message` id) and whether the bot can `search_read` `mail.message` by `model`, `res_id` and a body match (used to prove the note exists after an unclear reply).

## R4-D7. Rights for the write bot — ACL lines **VERIFIED**, end-to-end UNVERIFIED (L17)

`stock.group_stock_user`: `stock.picking` read/write/create/unlink ([GH/addons/stock/security/ir.model.access.csv#L7](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L7)), `stock.move` read/write/create ([#L14](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L14)), `stock.quant` read/write/create ([#L21](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L21)), `stock.move.line` full ([#L32](https://github.com/odoo/odoo/blob/61d8ae93ae5d2af016a794f67df3f1bb3df1d94f/addons/stock/security/ir.model.access.csv#L32)). Reading `sale.order` needs a Sales group (the L11 bot did not have one; UNVERIFIED which is lowest).

## UNVERIFIED (Odoo, R4) → live gate L17 `live_l17_odoo_dispatch_split`

1. Line where `sale_stock` sets the picking `move_type` from `picking_policy`.
2. Unit of `forecast_availability` on unreserved outgoing moves; both forecast computes readable over JSON-2 by the bot.
3. Lowest groups for the dispatch bot: read `sale.order` + `action_assign` + `action_split_transfer` + `message_post` (start: `stock.group_stock_user` + `sales_team.group_sale_salesman`). **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 CE, fresh local db `verzo`, gate L17)**: plain salesman read `[]` for an order owned by another user (own-orders rule); `base.group_user` + `stock.group_stock_user` + **`sales_team.group_sale_salesman_all_leads`** passes every call. See "Gate run L17".
4. `action_split_transfer` result on the 80 / 56 / 24 case: original keeps 56 reserved and `assigned`; backorder holds 24 with `backorder_id`; return value over JSON-2; second call → `UserError` and nothing written. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 CE, fresh local db `verzo`, gate L17)** except the return value (not kept): see "Gate run L17".
5. `message_post` return value; `mail.message` `search_read` by the bot. **OBSERVED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 CE, fresh local db `verzo`, gate L17)**: returns `[<message id>]`; the bot reads it back. See "Gate run L17".
6. Multi-step delivery routes (pick → pack → ship): WF-08 refuses them (`multi_step_route`); the picking chain was not read.

## Gate run L17 — VERIFIED (live, 2026-11-30, self-hosted Odoo 19.0-20261123 Community, fresh local db `verzo`)

`live_l17_odoo_dispatch_split` passed on a throwaway local `odoo:19` container (SANDBOX.md §1b), seeded by `sandbox/odoo_seed.py`: product with 56 on hand, a confirmed sale order for 80 (`picking_policy` direct), a confirmed PO for 24 due Thursday. Containers, network, volumes and the `odoo:19` image were removed after the run.

- **Run 1 failed** at the first read: the dispatch bot with `sales_team.group_sale_salesman` got `[]` from `sale.order search_read [["name","=","S00002"]]`. The order belongs to the admin; a plain salesman sees only own or unassigned orders (sale `ir_rules.xml`, R2 rights table). A dispatch bot checks anyone's orders, so the seed now gives **`sales_team.group_sale_salesman_all_leads`** (Sales / All Documents). With it, run 2 passed.
- Dispatch bot groups that pass every L17 call: `base.group_user`, `stock.group_stock_user`, `sales_team.group_sale_salesman_all_leads`. Not tried lower.
- Asserted by the test (passed): bot reads `free_qty`; `stock.picking/action_assign` allowed, after it the move holds `quantity` 56; `action_split_transfer` passes and creates exactly one backorder; a second split is refused; `sale.order/message_post` allowed; the note reads back once.

```
=== OBSERVED L17: stock.move search_read [["picking_id","in",[5,6]]] fields ["picking_id", "product_uom_qty", "quantity", "state"] ===
[{"id":7,"picking_id":[5,"WH/OUT/00002"],"product_uom_qty":56.0,"quantity":56.0,"state":"assigned"},
 {"id":8,"picking_id":[6,"WH/OUT/00003"],"product_uom_qty":24.0,"quantity":0.0,"state":"confirmed"}]
=== OBSERVED L17: second action_split_transfer [5] ===
{"class":"validation","code":"odoo.exceptions.UserError","http_status":422,
 "detail":"Odoo rejected the request: WH/OUT/00002: Nothing to split, all demand is done. For split you need at least one line not fully fulfilled"}
=== OBSERVED L17: sale.order message_post [2] ===
[152]
=== OBSERVED L17: mail.message search_read [["model","=","sale.order"],["res_id","=",2],["body","ilike","Ready for dispatch (L17 1796076537)"]] fields ["id","message_type","subtype_id","body"] ===
[{"body":"<p>Ready for dispatch (L17 1796076537)</p>","id":152,"message_type":"comment","subtype_id":[2,"Note"]}]
```

- Split: the original picking keeps 56 reserved (`assigned`); the backorder holds the other 24, unreserved (`confirmed`), as R4-D5 derived from the code. The repeat-safety claim holds: the second call is a `UserError` (JSON-2 → HTTP 422).
- Still UNVERIFIED (the run kept only the last 80 output lines, so these blocks were lost; the asserts passed): the raw `sale.order` read, the unit of `forecast_availability`, the `action_assign` / `action_split_transfer` return values. Items 1 (`move_type` line) and 6 (multi-step routes) were not part of L17.
