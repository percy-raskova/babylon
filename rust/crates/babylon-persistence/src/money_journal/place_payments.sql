-- $1 campaign; $2 period; $3 the location key of one place.
-- What the accounts of the place paid and were paid in the period, by where the other end stands and what
-- the money was for. A service is told by the industry that did it.
WITH home AS MATERIALIZED (
  SELECT account_kind,account_id FROM public.v_observer_economic_flow_account_v1
  WHERE campaign_id=$1 AND location_key=$3::text
), moved AS MATERIALIZED (
  SELECT s.purpose,s.reference_kind,s.payer_kind,s.payer_id,s.recipient_kind,s.recipient_id,s.amount_micros,
    p.account_id IS NOT NULL AS from_here, r.account_id IS NOT NULL AS to_here
  FROM public.v_observer_economic_payment_v1 s
  LEFT JOIN home p ON (p.account_kind,p.account_id)=(s.payer_kind,s.payer_id)
  LEFT JOIN home r ON (r.account_kind,r.account_id)=(s.recipient_kind,s.recipient_id)
  WHERE s.campaign_id=$1 AND s.resolve_tick=$2::bigint
    AND (p.account_id IS NOT NULL OR r.account_id IS NOT NULL)
), ends AS MATERIALIZED (
  SELECT a.account_kind,a.account_id,a.location_key,a.industry_label
  FROM public.v_observer_economic_flow_account_v1 a WHERE a.campaign_id=$1
    AND (a.account_kind,a.account_id) IN (
      SELECT payer_kind,payer_id FROM moved UNION SELECT recipient_kind,recipient_id FROM moved)
)
SELECT CASE WHEN m.from_here AND m.to_here THEN 'inside' WHEN m.from_here THEN 'out' ELSE 'in' END AS side,
  CASE WHEN m.from_here AND m.to_here THEN NULL WHEN m.from_here THEN r.location_key ELSE p.location_key END AS far_end,
  m.purpose,m.reference_kind,
  CASE WHEN m.reference_kind='service' THEN r.industry_label END AS trade,
  sum(m.amount_micros)::text AS amount,
  bool_and(p.account_id IS NOT NULL AND r.account_id IS NOT NULL) AS valid
FROM moved m
LEFT JOIN ends p ON (p.account_kind,p.account_id)=(m.payer_kind,m.payer_id)
LEFT JOIN ends r ON (r.account_kind,r.account_id)=(m.recipient_kind,m.recipient_id)
GROUP BY 1,2,3,4,5 ORDER BY 1,2,3,4,5
