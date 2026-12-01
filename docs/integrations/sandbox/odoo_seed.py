# odoo shell -d verzo < seed.py ; prints one line "SEEDJSON:{...}" (holds keys: never echo)
import json, time, datetime

def commit_gap():
    env.cr.commit()
    time.sleep(2.2)

U = env['res.users']
gf = 'group_ids' if 'group_ids' in U._fields else 'groups_id'
co = env.ref('base.main_company')
co.write({'po_double_validation': 'two_step', 'po_double_validation_amount': 0})
admin = env.ref('base.user_admin')

def bot(login, xmlids):
    g = [env.ref(x).id for x in xmlids]
    return U.create({'name': login, 'login': login, gf: [(6, 0, g)],
                     'company_id': co.id, 'company_ids': [(6, 0, [co.id])]})

read_bot = bot('verzo-read-bot', ['base.group_user', 'purchase.group_purchase_user',
                                  'account.group_account_readonly', 'stock.group_stock_user'])
write_bot = bot('verzo-write-bot', ['base.group_user', 'purchase.group_purchase_user',
                                    'stock.group_stock_user', 'stock.group_stock_manager'])
exp = datetime.datetime.now() + datetime.timedelta(days=89)
K = env['res.users.apikeys']
read_key = K.with_user(read_bot)._generate(None, 'verzo-l11', exp)
write_key = K.with_user(write_bot)._generate(None, 'verzo-l12', exp)

P = env['res.partner']
v = P.create({'name': 'Verzo Vendor A', 'supplier_rank': 1})
w = P.create({'name': 'Verzo Vendor B', 'supplier_rank': 1})
cust = P.create({'name': 'Verzo Customer', 'customer_rank': 1})
buy = env.ref('purchase_stock.route_warehouse0_buy')

def prod(name, seller):
    vals = {'name': name, 'type': 'consu', 'is_storable': True, 'route_ids': [(6, 0, [buy.id])],
            'standard_price': 10, 'list_price': 20}
    if seller:
        vals['seller_ids'] = [(0, 0, {'partner_id': seller.id, 'price': 10, 'min_qty': 1, 'delay': 3})]
    return env['product.product'].create(vals)

p1 = prod('Verzo Maize 50kg', v)
p2 = prod('Verzo Beans 25kg', v)
p3 = prod('Verzo Fertilizer 10kg', v)
p4 = prod('Verzo Seeds 1kg', None)
wh = env['stock.warehouse'].search([('company_id', '=', co.id)], limit=1)
stock = wh.lot_stock_id

PO = env['purchase.order'].with_user(admin)
rfq = PO.create({'partner_id': w.id, 'order_line': [
    (0, 0, {'product_id': p2.id, 'product_qty': 3, 'price_unit': 9}),
    (0, 0, {'product_id': p3.id, 'product_qty': 4, 'price_unit': 8})]})
po = PO.create({'partner_id': v.id, 'order_line': [
    (0, 0, {'product_id': p1.id, 'product_qty': 10, 'price_unit': 10})]})
commit_gap()
po.button_confirm()
if po.state == 'to approve':
    po.button_approve()
commit_gap()

pick = po.picking_ids
pick.move_ids.quantity = 6
res = pick.button_validate()
if isinstance(res, dict) and res.get('res_model') == 'stock.backorder.confirmation':
    env['stock.backorder.confirmation'].with_context(res['context']).create({}).process()
commit_gap()

po.action_create_invoice()
bill = po.invoice_ids
bill.invoice_date = datetime.date.today()
commit_gap()
bill.action_post()
commit_gap()

# stock on hand for p2..p4 is 0 (orderpoints below min); p1 gets an inventory adjustment into WH/Stock
env['stock.quant'].with_context(inventory_mode=True).create(
    {'product_id': p1.id, 'location_id': stock.id, 'inventory_quantity': 26}).action_apply_inventory()

so = env['sale.order'].create({'partner_id': cust.id, 'order_line': [
    (0, 0, {'product_id': p1.id, 'product_uom_qty': 2, 'price_unit': 20})]})
so.action_confirm()
dl = so.picking_ids
dl.move_ids.quantity = 2
dl.button_validate()
inv = so._create_invoices()
inv.action_post()

# L17 dispatch (WF-08): 56 on hand, a confirmed SO for 80 (one-step delivery), 24 inbound Thursday.
# All Documents: plain salesman sees only own or unassigned orders (facts: sale ir_rules), and L17 run 1 read [].
dispatch_bot = bot('verzo-dispatch-bot', ['base.group_user', 'stock.group_stock_user',
                                          'sales_team.group_sale_salesman_all_leads'])
dispatch_key = K.with_user(dispatch_bot)._generate(None, 'verzo-l17', exp)
p5 = prod('Verzo Dispatch Maize 10kg', v)
env['stock.quant'].with_context(inventory_mode=True).create(
    {'product_id': p5.id, 'location_id': stock.id, 'inventory_quantity': 56}).action_apply_inventory()
thursday = datetime.datetime.now() + datetime.timedelta(days=(3 - datetime.date.today().weekday()) % 7 or 7)
inbound = PO.create({'partner_id': v.id, 'date_planned': thursday, 'order_line': [
    (0, 0, {'product_id': p5.id, 'product_qty': 24, 'price_unit': 10, 'date_planned': thursday})]})
inbound.button_confirm()
if inbound.state == 'to approve':
    inbound.button_approve()
dso = env['sale.order'].create({'partner_id': cust.id, 'picking_policy': 'direct', 'order_line': [
    (0, 0, {'product_id': p5.id, 'product_uom_qty': 80, 'price_unit': 20})]})
dso.action_confirm()
dpick = dso.picking_ids.filtered(lambda x: x.state not in ('done', 'cancel'))
dpick.do_unreserve()
commit_gap()

OP = env['stock.warehouse.orderpoint']
def op(p):
    return OP.create({'product_id': p.id, 'warehouse_id': wh.id, 'location_id': stock.id,
                      'product_min_qty': 10, 'product_max_qty': 20, 'trigger': 'manual',
                      'route_id': buy.id})
oa, ob, oc = op(p2), op(p3), op(p4)
env.cr.commit()

print('SEEDJSON:' + json.dumps({
    'read_key': read_key, 'write_key': write_key, 'company': co.id, 'rfq': rfq.id,
    'po': po.id, 'po_state': po.state, 'picking_states': pick.mapped('state') + po.picking_ids.mapped('state'),
    'bill': bill.id, 'bill_state': bill.state, 'so': so.id, 'delivery_state': dl.state,
    'ops': [oa.id, ob.id], 'op_no_vendor': oc.id, 'stock_loc': stock.id,
    'products': [p1.id, p2.id, p3.id, p4.id],
    'dispatch_key': dispatch_key, 'dispatch_so': dso.name, 'dispatch_picking': dpick.ids,
    'dispatch_product': p5.id, 'warehouse': wh.id}))
