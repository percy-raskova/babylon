-- $1 campaign; $2 period.
-- What the businesses of each place had in hand and in stock when the period opened and closed, and what the
-- goods they sold in it had cost them.
-- The join is a full one because no plan runs that row by row: just after a period closes the planner still
-- expects one statement, and compared every business with every other. A row with only one side is not valid.
WITH businesses AS (
  SELECT account_id,location_key FROM public.v_observer_economic_flow_account_v1
  WHERE campaign_id=$1 AND account_kind='site_cash'
), statements AS (
  SELECT site_id,closing_total_assets_micros,
    opening_cash_micros+opening_purchase_reserves_micros+opening_payroll_reserves_micros AS cash_opening,
    closing_cash_micros+closing_purchase_reserves_micros+closing_payroll_reserves_micros AS cash_closing,
    opening_inventory_micros AS stock_opening,closing_inventory_micros AS stock_closing,
    income_cost_of_goods_sold_micros AS sold
  FROM public.v_observer_site_statement_v1 WHERE campaign_id=$1 AND resolve_tick=$2::bigint
)
SELECT a.location_key AS place,
  sum(s.cash_opening)::text AS cash_opening,sum(s.cash_closing)::text AS cash_closing,
  sum(s.stock_opening)::text AS stock_opening,sum(s.stock_closing)::text AS stock_closing,
  sum(s.sold)::text AS sold,
  count(*)=count(s.site_id) AND bool_and(s.closing_total_assets_micros IS NOT NULL) AS valid
FROM businesses a FULL JOIN statements s ON s.site_id=a.account_id
GROUP BY 1 ORDER BY 1
