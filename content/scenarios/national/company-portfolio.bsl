; The least rate of profit at which a company's workplace may buy machines (ADR314 A19, ADR421). A workplace that
; made it on the money tied up in it buys with its own money. One that made less buys none and runs down. What the
; company itself holds goes to the highest rate first, and today it holds nothing: it passes on all it is paid.
; Only a game without growth out of surplus (ADR463) holds this rule: with it, each business judges for itself.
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
