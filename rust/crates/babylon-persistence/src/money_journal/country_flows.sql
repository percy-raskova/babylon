-- $1 campaign; $2 period.
-- Every settled payment of the period, by where its two ends stand and what it was for. A service is told by the
-- industry that did it.
WITH ends AS MATERIALIZED (
  SELECT account_kind,account_id,location_key,industry_label
  FROM public.v_observer_economic_flow_account_v1 WHERE campaign_id=$1
)
SELECT p.location_key AS payer,r.location_key AS recipient,s.purpose,s.reference_kind,
  CASE WHEN s.reference_kind='service' THEN r.industry_label END AS trade,
  sum(s.amount_micros)::text AS amount,
  bool_and(p.account_id IS NOT NULL AND r.account_id IS NOT NULL) AS valid
FROM public.v_observer_economic_payment_v1 s
LEFT JOIN ends p ON (p.account_kind,p.account_id)=(s.payer_kind,s.payer_id)
LEFT JOIN ends r ON (r.account_kind,r.account_id)=(s.recipient_kind,s.recipient_id)
WHERE s.campaign_id=$1 AND s.resolve_tick=$2::bigint
GROUP BY 1,2,3,4,5 ORDER BY 1,2,3,4,5
