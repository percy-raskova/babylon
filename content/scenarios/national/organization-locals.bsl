; The organization's locals (ADR420 K3, ADR423): it holds a local at each workplace where enough of its members work.
; An organization that holds others works more like an institution, and what it holds is counted from its parts.
;
; The engine writes how many of the organization's members work at each workplace as the period opened
; (business/organized-members) and how many it has in all (organization/members). These rules count, end and
; found the locals. A local is an organization like any other, held by exactly one.

; A local counts the members who work at its workplace. With fewer than three left it is no unit, and it ends.
(rule organizer/counting-locals
  :role mechanic
  :evidence designed
  :material-basis "A local is the members who work at its place. It grows and shrinks with them and ends when fewer than three are left."
  :fuel 100000
  (anchor :after ooda)
  (bindings
    (binding members :field organization/members)
    (binding workplaces :expr (fold count (neighbors self EdgeType/ORGANIZES :out NodeType/BUSINESS) it))
    (binding there :expr
      (fold sum (neighbors self EdgeType/ORGANIZES :out NodeType/BUSINESS) (field-of it business/organized-members))))
  (when (> workplaces 0))
  (effects
    (guard (and (>= there 3) (!= there members))
      (update-node self organization/members (set there)))
    (guard (< there 3)
      (for-each (neighbors self EdgeType/ORGANIZES :out NodeType/BUSINESS) :as workplace
        (emit EventType/LOCAL_DISSOLVED (workplace workplace) (local self)))
      (remove-node self))))

; The threshold is J. Peters, The Communist Party: A Manual on Organization (1935), chapter 3: "Shop Units should be
; organized in every factory, shop, mine, etc., where there are three or more members of the Party."
(rule organizer/standing-locals
  :role mechanic
  :evidence designed
  :material-basis "Members who work at one place meet there and act on it together. Three make a unit (Peters 1935, chapter 3)."
  :fuel 100000
  (anchor :after ooda)
  (bindings
    (binding there :field business/organized-members :optional :default 0)
    (binding locals :expr (fold count (neighbors self EdgeType/ORGANIZES :in NodeType/ORGANIZATION) it)))
  (when (and (>= there 3) (= locals 0)))
  (effects
    (for-each (nodes NodeType/ORGANIZATION) :as holder
      (guard (and (> (field-of holder organization/members) 0)
                  (= (fold count (neighbors holder EdgeType/HOLDS :in NodeType/ORGANIZATION) it) 0))
        (add-node NodeType/ORGANIZATION local
          (organization/kind OrgKind/CIVIL_SOCIETY)
          (organization/county-fips (field-of holder organization/county-fips))
          (organization/members there))
        (add-edge EdgeType/HOLDS holder local :strength 1.0c)
        (add-edge EdgeType/ORGANIZES local self :strength 1.0c)
        (emit EventType/LOCAL_FOUNDED (workplace self) (members there))))))
