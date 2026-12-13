#!/usr/bin/env bash
# Run against a disposable migrated database. All fixture rows live in temporary tables.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ADVISOR_TEST_DATABASE_URL:?Set ADVISOR_TEST_DATABASE_URL to a local test database}"
case "$ADVISOR_TEST_DATABASE_URL" in
  postgresql://localhost:*|postgresql://*@localhost:*|postgresql://127.0.0.1:*|postgresql://*@127.0.0.1:*) ;;
  *) echo 'Use a local PostgreSQL test instance' >&2; exit 1 ;;
esac
{
cat <<'SQL'
\set ON_ERROR_STOP on
BEGIN;
SET LOCAL statement_timeout='15s';
CREATE TEMP TABLE currencies AS SELECT * FROM public.currencies WITH NO DATA;
CREATE TEMP TABLE invoices AS SELECT * FROM public.invoices WITH NO DATA;
CREATE TEMP TABLE accounting_open_items AS SELECT * FROM public.accounting_open_items WITH NO DATA;
CREATE TEMP TABLE invoice_payments AS SELECT * FROM public.invoice_payments WITH NO DATA;
CREATE TEMP TABLE sales_recognitions AS SELECT * FROM public.sales_recognitions WITH NO DATA;
CREATE TEMP TABLE sales_returns AS SELECT * FROM public.sales_returns WITH NO DATA;
\set ws '01950000-0000-7000-8000-000000000001'
INSERT INTO currencies(id,workspace_id,asset_type,decimals) VALUES(md5('a')::uuid,:'ws','EUR',2),(md5('b')::uuid,:'ws','JPY',0);
INSERT INTO invoices(id,workspace_id,currency_id,total,paid_total,is_credit,status,due_date)
 SELECT md5(i::text)::uuid,:'ws',md5(CASE WHEN i%2=0 THEN 'a' ELSE 'b' END)::uuid,10001,1,false,'partially_paid',now()-interval '2 days' FROM generate_series(1,100000)i;
INSERT INTO accounting_open_items(id,workspace_id,classification,currency_id,residual,due_date) SELECT id,workspace_id,CASE WHEN currency_id=md5('a')::uuid THEN 'payable' ELSE 'receivable' END,currency_id,10000,current_date+2 FROM invoices;
INSERT INTO invoice_payments(invoice_id,workspace_id,is_paid,payment_method,date,amount) SELECT id,workspace_id,true,'cash',current_date-1,1 FROM invoices;
INSERT INTO sales_recognitions(id,workspace_id,currency_id,accounting_date,net) SELECT id,workspace_id,currency_id,current_date-1,10000 FROM invoices;
INSERT INTO sales_returns(id,recognition_id,workspace_id,net,state,accounting_date) SELECT id,id,workspace_id,500,'posted',current_date-1 FROM invoices;
ANALYZE pg_temp.invoices;
ANALYZE pg_temp.accounting_open_items;
ANALYZE pg_temp.sales_recognitions;
ANALYZE pg_temp.sales_returns;
ANALYZE pg_temp.invoice_payments;
\timing on
PREPARE outlook(uuid,date,boolean,boolean,boolean,text) AS
SQL
cat src/modules/attention/outlook.sql
cat <<'SQL'
;
EXECUTE outlook(:'ws',current_date,true,true,true,'UTC');
EXECUTE outlook(:'ws',current_date,true,true,true,'UTC');
EXECUTE outlook(:'ws',current_date,false,false,false,'UTC');
PREPARE signals(uuid,date,date,date,timestamptz,text[]) AS
SQL
cat src/modules/attention/advisor.sql
cat <<'SQL'
;
EXECUTE signals(:'ws',current_date-60,current_date-30,current_date,current_date::timestamptz,ARRAY['overdue','payables','returns']);
EXECUTE signals(:'ws',current_date-60,current_date-30,current_date,current_date::timestamptz,ARRAY['overdue','payables','returns']);
ROLLBACK;
SQL
} | psql -X "$ADVISOR_TEST_DATABASE_URL"
