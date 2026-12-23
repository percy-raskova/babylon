; Farming and the soil (ADR440), the metabolic rift on real land. Each LAND node is one place's farmland, held by the
; farms on its HOLDING hyperedge. The engine writes what those farms made in the last closed period; this rule says
; what that took out of the ground, and how many hours the next harvest takes because of it.
;
; Soil comes back at one pace everywhere. Work takes it out as fast as it is hard: land/open-wear is the erosion
; measured on the place's cropland over the loss it can bear, and it scales with what the farms make against what
; they made as the game opened. Under a wear of one the soil holds. Over it the soil falls, and since a thinner soil
; also loses less, it settles lower: a plateau, not a recovery. Part of every loss is gone for good, so the most the
; soil can come back to only ever falls. Nothing here names a period, a place or a price.
;
; Worn soil does not refuse to grow food. It takes more work for the same food, so land/hours-factor rises, and hiring,
; prices, wages and imports follow from the hours. A mod can change any land/ field that the engine does not own:
; land/pace, land/lasting-bps and land/open-wear set how land wears, and land/soil can be healed.
(rule metabolism/soil
  :role mechanic
  :evidence designed
  :material-basis "Farming that takes soil out faster than soil forms leaves less of it, part of that for good, and the same food then takes more work."
  :fuel 512
  (bindings
    (binding soil :field land/soil)
    (binding ceiling :field land/ceiling)
    (binding acres :field land/acres)
    (binding open-wear :field land/open-wear)
    (binding bearable :field land/bearable-pounds)
    (binding farm-share :field land/farm-share-bps)
    (binding pace :field land/pace)
    (binding lasting :field land/lasting-bps)
    (binding open-batches :field land/open-batches)
    (binding batches :field land/batches)
    (binding made :field land/made)
    (binding sent :field land/sent-abroad)
    ; A part of a whole is taken in the real lane, which subtracting 0c puts a whole number in.
    ; How hard the land was worked against the opening, and how much faster than it can bear it wore for that.
    (binding use :expr (if (> open-batches 0) (/ (- batches 0c) open-batches) (- 0 0c)))
    (binding wear-rate :expr (* use (/ (- open-wear 0c) 1000000)))
    (binding step :expr (/ (- pace 0c) 1000000))
    (binding worn :expr (* soil (* step wear-rate)))
    (binding back :expr (* ceiling step))
    (binding ceiling-next :expr (floor (- ceiling (* worn (/ (- lasting 0c) 10000)))))
    (binding healed :expr (floor (- (+ soil back) worn)))
    (binding under :expr (if (> healed ceiling-next) ceiling-next healed))
    ; A thousandth of the opening's soil is the least the engine carries: a thousand times the farm work.
    (binding soil-next :expr (if (> under 1000000) under 1000000))
    (binding farm :expr (/ (- farm-share 0c) 10000))
    (binding toil :expr (+ (- 1 farm) (* farm (/ (- 1000000000 0c) soil-next))))
    ; What left the fields in the period, in tons: thirteen periods a year, 2,000 pounds a ton.
    (binding tons :expr (* (/ (- acres 0c) 26000) (* bearable wear-rate)))
    (binding away :expr (if (> made sent) (/ (- sent 0c) made) (if (> sent 0) (- 1 0c) (- 0 0c)))))
  (when #t)
  (effects
    (update-node self land/soil (set soil-next))
    (update-node self land/ceiling (set (if (> ceiling-next 1000000) ceiling-next 1000000)))
    (update-node self land/hours-factor (set (floor (* toil 1000000000))))
    (update-node self land/tons-lost (set (floor tons)))
    (update-node self land/tons-lost-for-others (set (floor (* tons away))))))
