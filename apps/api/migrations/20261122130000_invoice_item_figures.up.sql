-- `v` as the API can hold and print it: 0 when, rounded at `dp` (the decimals it prints at),
-- it leaves rust_decimal's 28-digit range (|v| × 10^dp > 79228162514264337593543950335), so
-- "prints 0" holds as with the former checked Rust ops; else `v` cut to at most 28 significant
-- digits (never below `dp` decimals), so sqlx decodes it.
CREATE FUNCTION decimal_fit(v numeric, dp int) RETURNS numeric
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN CASE WHEN abs(round(v, dp)) * 10::numeric ^ dp > 79228162514264337593543950335
                THEN 0
                ELSE round(v, greatest(dp, least(scale(v), 28 - length(trunc(abs(v))::text))))
           END;

-- Display figures of invoice lines (Laravel HasItemPricing, ItemResource and the PDF columns),
-- exact numeric, percent as × 0.01. Per line (0-based n, array order): sum = q × p, discount =
-- sum × d %, total = sum − discount, vat_amount = total × (1 + v %) − total, total_incl, price
-- incl VAT, the discounted price incl VAT, discount incl VAT; purchase_each = the line's
-- purchase price when > 0, else the product's (`product_pps`, NULL = 0); its total and incl
-- VAT; marge_each = p × (1 − d %) − purchase_each when purchase_each > 0, else 0; marge_total;
-- marge_percentage = marge × 100 / single, NULL when purchase or single is 0; gross_incl = the
-- product's gross price (`gross_ps`, NULL = 0) incl VAT. Every column through decimal_fit at
-- the most decimals it prints at (8 where a PDF prints it at the currency's decimals).
CREATE FUNCTION invoice_item_figures(qs numeric[], ps numeric[], vs numeric[], ds numeric[],
                                     pps numeric[], product_pps numeric[], gross_ps numeric[])
    RETURNS TABLE (n int, sum numeric, discount numeric, total numeric, vat_amount numeric,
                   total_incl numeric, price_incl numeric, total_each_price_incl numeric,
                   discount_amount_incl numeric, purchase_each numeric, purchase_total numeric,
                   purchase_incl numeric, marge_each numeric, marge_total numeric,
                   marge_percentage numeric, gross_incl numeric)
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
AS $$
WITH i AS (
    SELECT (u.o - 1)::int AS n, u.q, u.p, 1 + u.v * 0.01 AS vc, u.d * 0.01 AS pct,
           CASE WHEN u.pp > 0 THEN u.pp ELSE coalesce(u.ppp, 0) END AS pe,
           coalesce(u.g, 0) AS g
    FROM unnest(qs, ps, vs, ds, pps, product_pps, gross_ps)
         WITH ORDINALITY u(q, p, v, d, pp, ppp, g, o)
    WHERE u.o <= cardinality(qs)
), s AS (
    SELECT i.*, i.q * i.p AS sum, i.q * i.p * i.pct AS disc, i.p * (1 - i.pct) AS single
    FROM i
), t AS (
    SELECT s.*, s.sum - s.disc AS total,
           CASE WHEN s.pe > 0 THEN s.single - s.pe ELSE 0 END AS marge
    FROM s
)
SELECT t.n,
       decimal_fit(t.sum, 8),
       decimal_fit(t.disc, 8),
       decimal_fit(t.total, 8),
       decimal_fit(t.total * t.vc - t.total, 8),
       decimal_fit(t.total * t.vc, 8),
       decimal_fit(t.p * t.vc, 8),
       decimal_fit(t.p * t.vc * (1 - t.pct), 4),
       decimal_fit(t.disc * t.vc, 2),
       decimal_fit(t.pe, 2),
       decimal_fit(t.pe * t.q, 2),
       decimal_fit(t.pe * t.vc, 2),
       decimal_fit(t.marge, 2),
       decimal_fit(t.marge * t.q, 2),
       -- Scale 40 before dividing: the quotient keeps ≥ 40 decimals before decimal_fit cuts it.
       CASE WHEN t.pe <> 0 AND t.single <> 0
            THEN decimal_fit(round((t.single - t.pe) * 100, 40) / t.single, 2) END,
       decimal_fit(t.g * t.vc, 8)
FROM t
ORDER BY t.n
$$;

-- Excl VAT unit price of a refund `ret` (incl `vat` %) over `q` units, at the items column's
-- 8 decimals: ret × 100 / ((100 + vat) × q), rounded once, exactly, half away from zero.
-- NULL where it has no value: a zero divisor or past rust_decimal's range.
CREATE FUNCTION money_refund_unit(ret numeric, vat numeric, q numeric) RETURNS numeric
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN (SELECT CASE WHEN abs(u) <= 79228162514264337593543950335 THEN u END
            FROM (SELECT round(money_round_div(ret * 10000000000, nullif((100 + vat) * q, 0))
                               / 100000000, 8) AS u) x);
