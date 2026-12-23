; Capital goes where profit is (ADR314 A19). At each close a company's workplaces are ranked by the profit they
; made on the money tied up in them. The script gives the order: the least rate of profit at which the company
; puts money in. Its money then goes down the ranking, the best first, until it is gone or the rate is reached.
; A company is an organization (ADR420). An organization of another kind holds no such evidence and orders nothing.
(rule company/portfolio-investment
  :role mechanic
  :evidence designed
  :material-basis "What money costs the company in a period. Nothing is put where it would earn less than that."
  :fuel 64
  (anchor :after ooda)
  (bindings
    (binding current-period :tick)
    (binding evidence-period :field organization/evidence-period :optional :default 0)
    (binding money-cost :field organization/money-cost :optional :default 0))
  (when (= evidence-period current-period))
  (effects
    (update-node self organization/least-rate (set money-cost))
    (update-node self organization/order-period (set current-period))))
