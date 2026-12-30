; The world abroad (ADR392): how a region breaks away and stops sending the country what its labour makes. The
; Director, 2026-12-23: "Periphery should lose it in response to a number of things, such as political
; instability, the success of revolutionary movements abroad ... each of these trade alliances is their own
; nation, has their own contradictions, everything is interconnected". And on 2026-12-17: "the first world can
; have a revolution due to a combination of losing access to peripheral labor + an organized domestic
; resistance. they create the conditions as a cascading effect."
;
; Each region is one actor here, and it is weighed as a class is at home: it goes over to its movement once it
; survives better with the movement than by going along. With the movement, that is the Director's "Keep O/R":
; the hours its own members give over the hours of police its government pays for. Other revolutions can help win
; people over, and it's those people who face the police (the Director, 2026-12-29: "Slow it down"). Going along, it is the part of
; its working hours that its wages bring back; the rest feeds the rent of others. No rule here reads the
; calendar, and no period is named anywhere.
;
; The engine writes how each region's people lived in the last closed period. These rules run before the material
; period, so the period's own dispatch already sends less. A mod can write the same fields after the period, for the
; next one: region/limited and region/limit-grams shut a region or open it again, region/profits-stay
; keeps what its workplaces earn for owners elsewhere, and region/members, region/holder or the prices move its
; politics.
(intrinsic floor :params (real) :returns int :cost 5)

; What each region lends to the sums over all regions that the next rule reads. It also carries the fields that a
; mod may write into the period as they stand: a field that two rules write needs one that always sets it first.
(rule imperial-rent/abroad-p1-solidarity
  :role mechanic
  :evidence designed
  :material-basis "A movement that holds its region has no police at home to face, so it sends the hours its members give to the movements that still fight."
  :fuel 64
  (bindings
    (binding holder :field region/holder)
    (binding members :field region/members)
    (binding limited :field region/limited)
    (binding limit-grams :field region/limit-grams)
    (binding profits-stay :field region/profits-stay)
    (binding member-hours :field region/member-hours))
  (when #t)
  (effects
    (update-node self region/holder (set holder))
    (update-node self region/members (set members))
    (update-node self region/limited (set limited))
    (update-node self region/limit-grams (set limit-grams))
    (update-node self region/profits-stay (set profits-stay))
    (update-node self region/sent-hours (set (if (= holder 3) (* members member-hours) 0)))
    (update-node self region/needs-aid (set (if (= holder 2) 1 0)))))

; The movement's period. Its hours, and those that movements abroad send, win people over: each takes recruit-hours, and only those join whom the
; order shorts, so of every person met the part that joins is the part of their hours that wages do not bring
; back, less the part already in the movement. The police find members only among everyone they meet, so an
; arrest lands on the movement as often as its members stand among the people. Both are counts of meetings; no
; curve is imposed. How the period's organizing goes is a draw: nothing comes of it, it goes as counted, or
; twice as well. `region/members-by-help` keeps how many of the members the hours from abroad have brought, over all
; the periods they came: today's movement less the one the same draws would have left without them.
(rule imperial-rent/abroad-p2-movement
  :role mechanic
  :evidence designed
  :material-basis "A movement grows by the hours its members and other revolutions give it, among people whose hours go to others, and loses members to the police that its government's taxes pay for."
  :fuel 512
  (bindings
    (binding holder :field region/holder)
    (binding persons :field region/persons)
    (binding given :field region/hours-given)
    (binding back :field region/hours-back)
    (binding state-hours :field region/state-hours)
    (binding members :field region/members)
    (binding by-help :field region/members-by-help)
    (binding police-before :field region/police-hours)
    (binding needs-aid :field region/needs-aid)
    (binding member-hours :field region/member-hours)
    (binding recruit-hours :field region/recruit-hours)
    (binding arrest-hours :field region/arrest-hours)
    (binding police-bps :field region/police-bps)
    (binding sent :expr (fold sum (nodes NodeType/REGION) (field-of it region/sent-hours)))
    (binding fighting :expr (fold sum (nodes NodeType/REGION) (field-of it region/needs-aid)))
    (binding acts :expr (and (= holder 2) (> persons 0) (> given 0)))
    (binding aid :expr (if (> fighting 0) (floor (* sent (/ needs-aid fighting))) 0))
    (binding fielded :expr (+ (* members member-hours) aid))
    (binding police :expr (floor (* state-hours (/ police-bps 10000))))
    (binding joined :expr (if acts (/ members persons) (- 0 0c)))
    (binding shorted :expr (if (and acts (< back given)) (/ (- given back) given) (- 0 0c)))
    (binding open-to-it :expr (if (> shorted joined) (- shorted joined) (- 0 0c)))
    (binding won :expr (if acts (floor (* fielded (/ open-to-it recruit-hours))) 0))
    (binding arrested :expr (if acts (floor (* police (/ joined arrest-hours))) 0))
    (binding left :expr (if (> members arrested) (- members arrested) 0))
    (binding quiet :expr left)
    (binding steady :expr (+ left won))
    (binding surge :expr (+ left (* won 2)))
    (binding own :expr (if (> members by-help) (- members by-help) 0))
    (binding own-joined :expr (if acts (/ own persons) (- 0 0c)))
    (binding own-open :expr (if (> shorted own-joined) (- shorted own-joined) (- 0 0c)))
    (binding own-fielded :expr (* own member-hours))
    (binding own-won :expr (if acts (floor (* own-fielded (/ own-open recruit-hours))) 0))
    (binding own-arrested :expr (if acts (floor (* police (/ own-joined arrest-hours))) 0))
    (binding own-left :expr (if (> own own-arrested) (- own own-arrested) 0))
    (binding own-steady :expr (+ own-left own-won))
    (binding own-surge :expr (+ own-left (* own-won 2))))
  (when acts)
  (effects
    (update-node self region/aid-hours (set aid))
    (update-node self region/police-hours-before (set police-before))
    (update-node self region/police-hours (set police))
    (choose :sample imperial-rent/organizing-abroad :slot 0
      (branch OrganizingAbroad/QUIET
        :mass 0.25m
        (effects
          (update-node self region/members (set quiet))
          (update-node self region/members-by-help (set (if (> quiet own-left) (- quiet own-left) 0)))
          (update-node self region/movement-hours (set (* quiet member-hours)))))
      (branch OrganizingAbroad/STEADY
        :mass 0.5m
        (effects
          (update-node self region/members (set steady))
          (update-node self region/members-by-help (set (if (> steady own-steady) (- steady own-steady) 0)))
          (update-node self region/movement-hours (set (* steady member-hours)))))
      (branch OrganizingAbroad/SURGE
        :mass 0.25m
        (effects
          (update-node self region/members (set surge))
          (update-node self region/members-by-help (set (if (> surge own-surge) (- surge own-surge) 0)))
          (update-node self region/movement-hours (set (* surge member-hours))))))))

; The break. Taking power is no draw: it is settled by what each side fields, and the region's own members are all
; its movement fields. The region's cause is what tipped it: without the members that hours from abroad ever brought,
; or against the police of the period before, would it have held?
(rule imperial-rent/labour-access
  :role mechanic
  :evidence designed
  :material-basis "A region whose people survive better with their movement than by going along changes hands. Its working people hold it now, and from this period on it sends the country nothing: no goods, and no profits to owners outside it."
  :fuel 256
  (bindings
    (binding holder :field region/holder)
    (binding given :field region/hours-given)
    (binding back :field region/hours-back)
    (binding fielded :field region/movement-hours)
    (binding members :field region/members)
    (binding by-help :field region/members-by-help)
    (binding member-hours :field region/member-hours)
    (binding police :field region/police-hours)
    (binding police-before :field region/police-hours-before)
    (binding stands :expr (and (= holder 2) (> given 0) (> fielded 0)))
    (binding going-along :expr (if (and stands (< back given)) (/ back given) (- 1 0c)))
    (binding order-hours :expr (* police going-along))
    (binding order-hours-before :expr (* police-before going-along))
    (binding alone :expr (if (> members by-help) (* (- members by-help) member-hours) 0)))
  (when (and stands (> fielded order-hours)))
  (effects
    (update-node self region/holder (set 3))
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set 0))
    (update-node self region/profits-stay (set 1))
    (update-node self region/cause
      (set (if (<= alone order-hours) 2 (if (<= fielded order-hours-before) 3 1))))))
