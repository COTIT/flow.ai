DROP FUNCTION product_prices(numeric, numeric, numeric, boolean, boolean, numeric, numeric[],
                             numeric[], numeric[], numeric[], text, numeric, numeric, text,
                             numeric, text, int);
DROP FUNCTION price_band(numeric, numeric, numeric[], numeric[], numeric[], numeric[]);
DROP FUNCTION price_special(numeric, numeric, text, numeric, numeric, text, numeric, text, int);
DROP FUNCTION product_purchase_price(numeric, numeric, numeric, numeric, numeric);
DROP FUNCTION product_price_normalise(numeric, numeric, numeric, boolean);
DROP FUNCTION price_discounted(numeric, numeric);
DROP FUNCTION price_incl(numeric, numeric);
DROP FUNCTION money_minor(numeric, int);
DROP FUNCTION money_fits(numeric);
