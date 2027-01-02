; The labour aristocracy's break-up (ADR394). The port of content/rules/decomposition.bsl, which the game
; never ran. There a Designed share of the class, 15 and 85 in the hundred, was moved to two other classes
; once its wages failed. Here nobody is moved by a share: the class reading places every person each period
; by the hours their wages bring back (ADR342), so those whose bribe ran out already stand in another
; class. What the game lacked was the break-up itself, as something a player can see and a rule can read.
;
; It runs after the fundamental theorem has written the period's imperial rent on the class's body.
; class-body/persons-before and class-body/imperial-rent-before are this rule's own memory. A place where
; the class never stood carries neither, and an absent count is nobody.
(rule decomposition/labour-aristocracy
  :role mechanic
  :evidence derived
  :material-basis "The labour aristocracy loses those whose wages no longer bring back more hours than they give (ADR322 H1 and H4, ADR342). Its loss is the persons it held a period earlier less the persons it holds, and the imperial rent it had less the rent it has, each zero where it grew. Both are kept for the next comparison. No share, no threshold and no delay is set."
  :fuel 64
  (anchor :after contradiction)
  (bindings
    (binding relation :field class-body/relation)
    (binding persons :field class-body/persons)
    (binding persons-before :field class-body/persons-before :optional :default 0)
    (binding rent :field class-body/imperial-rent)
    (binding rent-before :field class-body/imperial-rent-before :optional :default 0)
    (binding shown :field class-body/fell-out :optional :default 0))
  (when (and (= relation ClassRelation/LABOUR_ARISTOCRACY)
             (or (> persons 0) (or (> persons-before 0) (> shown 0)))))
  (effects
    (update-node self class-body/fell-out
      (set (if (< persons persons-before) (- persons-before persons) (- persons persons))))
    (update-node self class-body/imperial-rent-lost
      (set (if (< rent rent-before) (- rent-before rent) (- rent rent))))
    (update-node self class-body/persons-before (set persons))
    (update-node self class-body/imperial-rent-before (set rent))))
