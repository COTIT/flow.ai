-- Product price maths (Laravel ProductPriceTrait + Product saving hook), exact in numeric:
-- every division rounds once, half away from zero, through money_round_div. Rust passes the
-- results through (formatting only).

-- `x` when Rust's Decimal can hold it, else NULL.
CREATE FUNCTION money_fits(x numeric) RETURNS numeric
    LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN CASE WHEN abs(x) <= 79228162514264337593543950335 THEN x END;

-- `v` (already at `dp` decimals) in minor units; NULL past bigint.
CREATE FUNCTION money_minor(v numeric, dp int) RETURNS bigint
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN (SELECT CASE WHEN m BETWEEN -9223372036854775808 AND 9223372036854775807
                        THEN m::bigint END
            FROM (SELECT round(v * 10::numeric ^ dp) AS m) x);

-- Price incl VAT: net × (100 + vat) / 100 (Laravel buildPriceIncl).
CREATE FUNCTION price_incl(net numeric, vat numeric) RETURNS numeric
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN net * (100 + vat) / 100;

-- Gross less a stored 0..100 discount % (CalculateProductPurchasePrice).
CREATE FUNCTION price_discounted(gross numeric, pct numeric) RETURNS numeric
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN gross * (100 - pct) / 100;

-- Laravel Product::normalizePriceImpact: with gross > 0, price (2 dp) and markup % (4 dp)
-- follow each other. `bad` names the field that drove a value out of range (price outside
-- 0..MAX, markup outside ±MAX); inputs pass through unchanged without a gross.
CREATE FUNCTION product_price_normalise(g numeric, p numeric, i numeric, impact_first boolean,
                                        OUT price numeric, OUT impact numeric, OUT bad text)
    LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE AS $$
DECLARE
    mx CONSTANT numeric := 9999999999999999.99999999;
BEGIN
    price := p;
    impact := i;
    IF g IS NULL OR g <= 0 OR (p IS NULL AND i IS NULL) THEN
        RETURN;
    END IF;
    IF i IS NOT NULL AND (impact_first OR p IS NULL) THEN
        IF NOT impact_first THEN
            impact := round(i, 4);
        END IF;
        price := round(g * (100 + impact) / 100, 2);
        IF price < 0 OR price > mx THEN
            bad := 'impact_on_price';
        END IF;
        RETURN;
    END IF;
    price := round(p, 2);
    IF price > mx THEN
        bad := 'price';
        RETURN;
    END IF;
    impact := money_round_div((price - g) * 1000000, g) * 0.0001;
    IF abs(impact) > mx THEN
        bad := 'price';
    END IF;
END $$;

-- Laravel buildPurchasePrice. `discount`: best live internal supplier discount %. A wholesale
-- markup above it wins; no discount: wholesale when > 0, else the supplier's wholesale; with
-- one: gross less it, or the supplier's wholesale when that comes to 0.
CREATE FUNCTION product_purchase_price(impact_w numeric, wholesale numeric,
                                       supplier_w numeric, discount numeric, gross numeric)
    RETURNS numeric LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN CASE
        WHEN impact_w > 0 AND impact_w > coalesce(CASE WHEN discount > 0 THEN discount END, 0)
            THEN wholesale
        WHEN discount IS NULL OR discount <= 0
            THEN CASE WHEN wholesale > 0 THEN wholesale ELSE supplier_w END
        ELSE coalesce(nullif(price_discounted(gross, discount), 0), supplier_w)
    END;

-- Laravel calculateSpecialPrice without a cart, for the product's own active offer: `base` is
-- the price being built, `raw` the stored net (cart-rule amounts use it).
CREATE FUNCTION price_special(base numeric, raw numeric, kind text, val numeric,
                              base_price numeric, rule text, dv numeric, dt text, cq int)
    RETURNS numeric LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN (
        SELECT CASE
            -- calculateLegacyPromotionalPrice: percentage and fixed use the frozen base price.
            WHEN rule IS NULL THEN CASE kind
                WHEN 'percentage' THEN coalesce(base_price, base) * (100 - val) / 100
                WHEN 'fixed' THEN coalesce(base_price, base) - val
                ELSE val END
            WHEN rule NOT IN ('global_discount', 'cross_product_discount', 'bogo') THEN CASE
                WHEN kind = 'percentage' THEN base * (100 - val) / 100
                WHEN kind = 'exact' THEN val
                WHEN dv IS NOT NULL AND dt = 'percentage' THEN base * (100 - dv) / 100
                WHEN dv IS NOT NULL AND dt = 'fixed' THEN greatest(base - dv, 0)
                ELSE base - val END
            WHEN amount > 0 THEN greatest(base - amount, 0)
            -- Laravel's fallback for rule-type offers: `type` against `value`.
            ELSE CASE kind
                WHEN 'percentage' THEN base * (100 - val) / 100
                WHEN 'exact' THEN val
                ELSE base - val END
        END
        FROM (SELECT CASE
                  WHEN dv IS NOT NULL AND t = 'percentage' THEN raw * dv / 100
                  WHEN dv IS NOT NULL AND t = 'fixed' THEN dv
                  WHEN dv IS NOT NULL AND t = 'free' THEN raw
                  WHEN dv IS NOT NULL AND t = 'bundle_price' THEN
                      CASE WHEN cq > 0 THEN raw - dv / cq ELSE 0 END
                  WHEN dv IS NULL AND t = 'percentage' THEN raw * val / 100
                  ELSE coalesce(dv, val)
              END AS amount
              -- A 0..100 value without a discount type counts as a percentage.
              FROM (SELECT coalesce(dt, CASE WHEN dv BETWEEN 0 AND 100 THEN 'percentage' END)
                           AS t) k) a);

-- Laravel buildPrice with a band: `v` incl VAT to the nearest step (a tie goes down,
-- GetRoundedPrice), less remove_amount (incl VAT). Returns the corrected price INCL VAT, or
-- NULL when no band holds `v` (both ends included, first in array order) or VAT is -100 %.
CREATE FUNCTION price_band(v numeric, vat numeric, froms numeric[], tos numeric[],
                           steps numeric[], removes numeric[])
    RETURNS numeric LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN (
        SELECT CASE
            WHEN coalesce(b.step, 0) = 0 THEN g
            WHEN abs(g - c * b.step) < abs(g - f * b.step) THEN c * b.step
            ELSE f * b.step
        END - coalesce(b.remove, 0)
        FROM (SELECT s AS step, r AS remove
              FROM unnest(froms, tos, steps, removes) WITH ORDINALITY AS u(fr, t, s, r, n)
              WHERE fr <= v AND v <= t AND 100 + vat <> 0
              ORDER BY n LIMIT 1) b,
             LATERAL (SELECT v * (100 + vat) / 100 AS g) gv,
             -- Exact floor / ceil of g / step: div truncates toward zero.
             LATERAL (SELECT q, g - q * b.step AS rest
                      FROM (SELECT CASE WHEN coalesce(b.step, 0) = 0 THEN 0
                                        ELSE div(g, b.step) END AS q) qq) d,
             LATERAL (SELECT CASE WHEN rest = 0 OR sign(rest) = sign(b.step) THEN q
                                  ELSE q - 1 END AS f) ff,
             LATERAL (SELECT CASE WHEN rest = 0 THEN f ELSE f + 1 END AS c) cc);

-- Laravel ProductPriceTrait getters: consumer, original (no offer), business and uncorrected
-- (business before the band), each excl VAT at 4 dp and incl VAT at 2 dp. With `from_gross`
-- (setting disable_double_discount_for_business) a product priced below gross starts its
-- business price from gross, and its consumer price too while an offer is active. A special
-- price never goes below 0. Bands: live price corrections in pick order. `kind` NULL: no offer.
CREATE FUNCTION product_prices(net numeric, gross numeric, impact numeric, excluded boolean,
                               from_gross boolean, vat numeric, froms numeric[],
                               tos numeric[], steps numeric[], removes numeric[], kind text,
                               val numeric, base_price numeric, rule text, dv numeric,
                               dt text, cq int)
    RETURNS TABLE (consumer numeric, consumer_incl numeric, original numeric,
                   original_incl numeric, business numeric, business_incl numeric,
                   uncorrected numeric, uncorrected_incl numeric)
    LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    WITH base AS (
        SELECT coalesce(impact < 0 AND from_gross, false) AS up
    ), offered AS (
        SELECT v.which,
               CASE WHEN kind IS NULL THEN v.v
                    ELSE coalesce(greatest(price_special(v.v, net, kind, val, base_price,
                                                         rule, dv, dt, cq), 0), v.v)
               END AS v
        FROM base,
             LATERAL (VALUES ('consumer', CASE WHEN up AND kind IS NOT NULL THEN gross
                                               ELSE net END),
                             ('business', CASE WHEN up THEN gross ELSE net END)) v(which, v)
        UNION ALL SELECT 'original', net
    ), banded AS (
        SELECT which, v,
               CASE WHEN NOT excluded THEN price_band(v, vat, froms, tos, steps, removes) END
                   AS g
        FROM offered
    ), out AS (
        SELECT which,
               money_fits(CASE WHEN g IS NULL THEN round(v, 4)
                               ELSE money_round_div(g * 1000000, 100 + vat) * 0.0001 END) AS x,
               money_fits(round(coalesce(g, price_incl(v, vat)), 2)) AS i,
               money_fits(round(v, 4)) AS raw_x,
               money_fits(round(price_incl(v, vat), 2)) AS raw_i
        FROM banded
    )
    SELECT c.x, c.i, o.x, o.i, b.x, b.i, b.raw_x, b.raw_i
    FROM out c, out o, out b
    WHERE c.which = 'consumer' AND o.which = 'original' AND b.which = 'business'
$$;
