; The coalition (ADR420 K3, ADR423): the organization and those whose agreements with it hold. It is one group of them
; all. It makes none of them a part of another, and it does nothing by itself; its members do.
;
; The engine writes on each organization of the standing contacts whether its agreement held as the period opened
; (organization/in-agreement). This rule keeps the group equal to those agreements. A group's members never change in
; place: when an agreement begins or lapses, the old group goes and a new one stands in its place.

(rule organizer/coalition
  :role mechanic
  :evidence derived
  :material-basis "Allies are those who have agreed to act together for now. The group lasts as long as the agreements do."
  :fuel 100000
  (anchor :after ooda)
  (bindings
    (binding members :field organization/members)
    (binding allies :expr
      (fold sum (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION)
        (field-of it organization/in-agreement))))
  (when
    (and (> members 0)
         (exists (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION) :as other
           (!= (field-of other organization/in-agreement)
               (fold count (hyperedges-of other HyperedgeType/COALITION) it)))))
  (effects
    (for-each (hyperedges-of self HyperedgeType/COALITION) :as old
      (remove-hyperedge old))
    (guard (= allies 1)
      (for-each (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION) :as partner
        (guard (= (field-of partner organization/in-agreement) 1)
          (add-hyperedge HyperedgeType/COALITION coalition (members self partner)))))
    (guard (= allies 2)
      (for-each (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION) :as ally
        (guard (and (= (field-of ally organization/in-agreement) 1)
                    (!= ally (select-max (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION)
                               (field-of it organization/in-agreement))))
          (add-hyperedge HyperedgeType/COALITION coalition
            (members self ally
              (select-max (neighbors self EdgeType/CONTACT :out NodeType/ORGANIZATION)
                (field-of it organization/in-agreement)))))))))
