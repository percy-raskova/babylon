; Access to the labour of the regions abroad (ADR392). The Director, 2026-12-17: "the first world can have a
; revolution due to a combination of losing access to peripheral labor + an organized domestic resistance. they
; create the conditions as a cascading effect." This rule is the first half, and an input for now: the scenario
; names the region, the period and what still arrives (`[[abroad.labour_loss]]`). Everything after it is the
; economy's own doing: fewer goods from abroad, fewer hours that wages at home command, less imperial rent, and
; households that weigh the order against the movement on what is left (ADR366).
;
; It runs before the material period, so the period's own dispatch already sends less. A mod or a card can
; write region/limited and region/limit-grams the same way, and setting region/limited to 0 opens the region
; again.
(intrinsic floor :params (real) :returns int :cost 5)

(rule imperial-rent/labour-access
  :role mechanic
  :evidence designed
  :material-basis "When a region abroad stops working for the country, the goods its labour made stop arriving: from the period the scenario names, the region sends at most the named part of what it sent in the period before."
  :fuel 64
  (bindings
    (binding period :tick)
    (binding loss-period :field region/loss-period)
    (binding kept :field region/kept-bps)
    (binding shipped :field region/shipped-grams))
  (when (= period loss-period))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set (floor (/ (* shipped kept) 10000))))))
