; Food stamps (ADR404): the United States' own food aid, which goes on when a jobless person's weekly benefit
; ends. The country's fund pays it (the program `food_stamps`), and this rule decides who is owed and how much. A
; mod, a card or a later government cuts it or widens it here.

; Who. A household whose income falls short of what its needs cost, and whose savings are no more than 3,000
; dollars a home, the federal limit. Federal law sets both tests; the states' looser ones are left out.

; How much. What the household lacks, and never more than its food costs. The law reckons it another way: the cost
; of a cheap diet less three tenths of income. In the game food takes four fifths of what a household needs, where
; the law reckons a third, so the law's sum would pay most of the country (ADR404).

; The work rule. An adult able to work who has been out of work for more than three periods is left out, unless a
; child is in their care. The game knows no parent, so each child keeps one jobless adult covered.
;
; The evidence is what the last close left on a county's household, in whole dollars and living persons:
; living-persons and homes (household/persons is the opening's count for the whole game), needs-cost and food-cost
; at the prices its sellers post, income after tax and without these stamps, savings, children, and out-of-work,
; the jobless past the program's limit of periods. The next close pays food-stamps.
(rule vitality/food-stamps
  :role mechanic
  :evidence derived
  :material-basis "A household whose income does not cover its needs, with savings under the federal limit, is owed what it lacks, up to the cost of its food, for the persons the work rule covers (Food and Nutrition Act of 2008, sections 5, 6 and 8, as the game's pools can hold it; ADR404)."
  :fuel 96
  (bindings
    (binding persons :field household/living-persons :optional :default 0)
    (binding homes :field household/homes :optional :default 0)
    (binding needs :field household/needs-cost :optional :default 0)
    (binding food :field household/food-cost :optional :default 0)
    (binding income :field household/income :optional :default 0)
    (binding savings :field household/savings :optional :default 0)
    (binding children :field household/children :optional :default 0)
    (binding jobless :field household/out-of-work :optional :default 0)
    (binding before :field household/food-stamps :optional :default 0)
    (binding lacking :expr (- needs income))
    (binding owed :expr (if (> savings (* homes 3000)) 0 (if (< lacking 0) 0 (if (< lacking food) lacking food))))
    (binding refused :expr (if (> jobless children) (- jobless children) 0))
    (binding covered :expr (if (> persons refused) (- persons refused) 0))
    (binding share :expr (if (> covered 0) (/ (* 1c covered) persons) 0c))
    (binding stamps :expr (* owed share)))
  (when (or (> stamps 0) (> before 0)))
  (effects
    (update-node self household/food-stamps (set stamps))
    (update-node self household/food-stamps-persons (set (if (> stamps 0) covered 0)))))
