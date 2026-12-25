; Farming, the soil (ADR440) and the wells (ADR511), the metabolic rift on real land. Each LAND node is one place's farmland, held by the
; farms on its HOLDING hyperedge. The engine writes what those farms made in the last closed period; this rule says
; what that took out of the ground, and how many hours the next harvest takes because of it.
;
; Soil forms at one pace everywhere, and very slowly. Work takes it out as fast as it is hard: land/open-wear is the
; erosion measured on the place's cropland over the soil that forms there, and it scales with what the farms make
; against what they made as the game opened. Under a wear of one the soil holds; over it the soil falls. Nothing
; brings a loss back but that forming, so what the fields lose is gone for anyone alive, and nothing here says so but
; the pace. Nothing here names a period, a place or a price.
;
; Worn soil does not refuse to grow food. It yields less for the same work, by what field trials find, so
; land/hours-factor rises, and hiring, prices, wages and imports follow from the hours. A mod can change any land/
; field that the engine does not own: land/pace and land/open-wear set how land wears, land/yield-loss-bps what worn
; soil costs, land/hand-yield what common land grows, and land/soil can be healed.
;
; Well water goes the same way, faster. The farms pump by how hard they work, land/wells-refill comes back whatever they
; do, and with the water goes the part of the harvest that grew on it, land/wells-loss-bps. A place whose water nobody
; has published pumps nothing here.
;
; An hour that members give to common land saves what an hour of the opening's farm work there wears away. Hour for
; hour is designed for play (Amendment AO): no published rate for tending by hand was found. Their work keeps soil and
; makes none, so it never saves more than the farms wear.
(rule metabolism/soil
  :role mechanic
  :evidence designed
  :material-basis "Farming that takes soil or well water out faster than they come back leaves less of them, and the same food then takes more work."
  :fuel 640
  (bindings
    (binding soil :field land/soil)
    (binding acres :field land/acres)
    (binding open-wear :field land/open-wear)
    (binding formed :field land/formed-pounds)
    (binding farm-share :field land/farm-share-bps)
    (binding pace :field land/pace)
    (binding yield-loss :field land/yield-loss-bps)
    (binding wells :field land/wells)
    (binding wells-loss :field land/wells-loss-bps)
    (binding pumped :field land/wells-pumped)
    (binding refill :field land/wells-refill)
    (binding open-batches :field land/open-batches)
    (binding batches :field land/batches)
    (binding made :field land/made)
    (binding sent :field land/sent-abroad)
    (binding open-hours :field land/open-hours)
    (binding hand-yield :field land/hand-yield)
    (binding common :field land/common-hours)
    ; A part of a whole is taken in the real lane, which subtracting 0c puts a whole number in.
    ; How hard the land was worked against the opening, and how much faster than soil forms it wore for that.
    (binding use :expr (if (> open-batches 0) (/ (- batches 0c) open-batches) (- 0 0c)))
    (binding wear-rate :expr (* use (/ (- open-wear 0c) 1000000)))
    (binding step :expr (/ (- pace 0c) 1000000000))
    (binding worn :expr (* soil (* step wear-rate)))
    (binding back :expr (* 1000000000 step))
    (binding farm :expr (/ (- farm-share 0c) 10000))
    ; The members' hours against the hours of farm work the opening took: they save the wear of as many, and no more
    ; than the farms wear.
    (binding offered :expr (if (> (* open-hours farm-share) 0) (/ (- common 0c) (* open-hours farm)) (- 0 0c)))
    (binding effort :expr (if (> offered use) use offered))
    (binding keep-rate :expr (* effort (/ (- open-wear 0c) 1000000)))
    (binding kept :expr (* soil (* step keep-rate)))
    (binding healed :expr (floor (- (+ soil (+ back kept)) worn)))
    (binding under :expr (if (> healed 1000000000) 1000000000 healed))
    (binding soil-next :expr (if (> under 0) under 0))
    ; The harvest falls with the soil: with all of it gone, by the whole of land/yield-loss-bps.
    (binding gone :expr (- 1 (/ (- soil-next 0c) 1000000000)))
    (binding yield :expr (- 1 (* (/ (- yield-loss 0c) 10000) gone)))
    ; The wells: what came back less what was pumped, never past the opening's nor under nothing.
    (binding drawn :expr (* use pumped))
    (binding held :expr (- (+ wells refill) 0c))
    (binding level :expr (if (> held drawn) (floor (- held drawn)) 0))
    (binding wells-next :expr (if (> level 1000000000) 1000000000 level))
    (binding drained :expr (- 1 (/ (- wells-next 0c) 1000000000)))
    (binding watered :expr (- 1 (* (/ (- wells-loss 0c) 10000) drained)))
    (binding toil :expr (+ (- 1 farm) (/ farm (* yield watered))))
    ; What left the fields in the period, in tons: thirteen periods a year, 2,000 pounds a ton.
    (binding whole-tons :expr (* (/ (- acres 0c) 26000) formed))
    (binding tons :expr (* whole-tons wear-rate))
    (binding food :expr (* common (* (/ (- hand-yield 0c) 1000000) yield)))
    (binding away :expr (if (> made sent) (/ (- sent 0c) made) (if (> sent 0) (- 1 0c) (- 0 0c)))))
  (when #t)
  (effects
    (update-node self land/soil (set soil-next))
    (update-node self land/wells (set wells-next))
    (update-node self land/hours-factor (set (floor (* toil 1000000000))))
    (update-node self land/tons-lost (set (floor tons)))
    (update-node self land/tons-lost-for-others (set (floor (* tons away))))
    (update-node self land/tons-kept (set (floor (* whole-tons keep-rate))))
    (update-node self land/acres-kept (set (floor (* acres effort))))
    (update-node self land/common-food (set (floor food)))))
