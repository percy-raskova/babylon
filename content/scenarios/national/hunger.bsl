; Hunger (ADR393). The port of the grinding attrition of content/rules/vitality-attrition.bsl, which the
; game never ran. The Director ruled its form: deaths are the persons who fail to clear subsistence, a
; count and never a curve (ADR191 R3), and the biological floor alone kills (ADR210 R13). The biological
; floor of the live game is food.

; People share. A household whose food covers half its need or more eats short together and buries nobody:
; in the Minnesota experiment of 1944 and 1945, 36 men lived 24 weeks on about 1,570 calories a day, half
; of the 3,200 that had kept them, and no death is recorded. So food feeds twice as many persons on half rations as
; it feeds in full, and those it cannot reach at half rations are the ones who go bare: of P persons with
; food for P - W, they are P - 2(P - W), which is 2W - P.

; A person outlives one period without food, and not two. The ten hunger strikers who died in the north
; of Ireland in 1981 lived 46 to 73 days, 61 in the middle (CAIN, Ulster University), and of whole
; four-week periods two, 56 days, come nearest. So the persons who starve are those who went bare in two
; periods running: the fewer of the two counts. No rate is set, and no constant.
;
; household/without-food is what the last close left: the living persons its food could not feed in full.
; household/without-food-before is this rule's own memory: of those who went bare a period earlier, the
; ones still alive. The close of this period buries household/starved. A household that never went hungry
; carries none of the three, and an absent count is nobody.
(rule vitality/hunger
  :role mechanic
  :evidence derived
  :material-basis "The persons of a household share its food down to half rations, which people outlive (Minnesota, 1944 to 1945). Those it cannot feed even so in two four-week periods running have starved: the fewer of the two counts (ADR191 R3, a count and no curve; ADR210 R13, the biological floor). Those who went bare for one period are remembered, and food in the next saves them."
  :fuel 64
  (bindings
    (binding persons :field household/living-persons :optional :default 0)
    (binding without :field household/without-food :optional :default 0)
    (binding before :field household/without-food-before :optional :default 0)
    (binding buried :field household/starved :optional :default 0)
    (binding shared :expr (- (+ without without) persons))
    (binding bare :expr (if (< shared 0) 0 (if (< shared without) shared without)))
    (binding starving :expr (if (< bare before) bare before)))
  (when (or (> bare 0) (or (> before 0) (> buried 0))))
  (effects
    (update-node self household/starved (set starving))
    (update-node self household/without-food-before (set (- bare starving)))))
