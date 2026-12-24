; Jails and prisons (ADR450 to ADR452): who is held, how people inside organize, and how an uprising starts and ends.
; It replaces the old pack `content/rules/control-ratio.bsl`, whose crisis was one number for the whole country, more
; than four prisoners a guard, and whose end was one test, half organized or genocide. The Director, 2026-12-23, on how
; an uprising ends: "Inside and outside". Half organized inside holds the prison, and winning also takes support outside.
;
; Each jail and prison is a workplace that a public agency holds, one PRISON node. People held stay in their class and
; in their household group; the node counts how many of them it holds. The Director's survival rule (2026-12-17) is
; read in persons: the people held rise once rising together carries more of them through than serving time quietly.
; With each other, that is the organized over the people the officers can hold by force, four an officer (the old
; pack's `carceral/control-capacity`). Going along, it is the part of what they need that the officers on duty can
; still deliver: meals, doors, yard, visits, care. No rule names a period, and no curve is imposed.
;
; The rules run before the material period and read what the engine measured at the last close: the hours that public
; work was paid for, the people out of work, and the hours the organization gave at each prison. A mod can write the
; same fields after the period.
(intrinsic floor :params (real) :returns int :cost 5)

; What each jail and prison opens the period with. Officers are the posts filled at the opening, by the part of that
; time's public hours that is still paid for. The police find people the same way, by their paid hours. The part of
; them held for selling or taking rises and falls with the hours people put into the street (ADR491), and the rest does
; not. A policy that the county votes in says whom of them the police still jail (ADR492). It also carries the fields that a mod may write into the period as they stand: a field that two rules write needs
; one that always sets it first.
(rule control-ratio/prison-p1-doors
  :role mechanic
  :evidence designed
  :material-basis "Public money pays the hours of the police and of the officers. The police's hours fill the jails, more so where more people live by the street, a jail sends part of its people on to prison, and a prison lets people go as their terms end."
  :fuel 512
  (bindings
    (binding held :field prison/held)
    (binding members :field prison/members)
    (binding families :field prison/families)
    (binding standing :field prison/standing)
    (binding since :field prison/since)
    (binding deaths :field prison/deaths)
    (binding moved :field prison/moved)
    (binding moved-members :field prison/moved-members)
    (binding filled :field prison/officers-open)
    (binding intake :field prison/intake-open)
    (binding leave-bps :field prison/leave-bps)
    (binding sent-bps :field prison/sent-bps)
    (binding elsewhere-bps :field prison/elsewhere-bps)
    (binding paid :field prison/public-hours)
    (binding paid-open :field prison/public-hours-open)
    (binding street :field prison/street-hours)
    (binding street-open :field prison/street-hours-open)
    (binding paid-for :expr (if (> paid-open 0) (/ paid paid-open) (- 1 0c)))
    (binding drug-bps :field prison/drug-bps)
    (binding theft-bps :field prison/theft-bps)
    (binding policing :field prison/policing)
    (binding jailed-bps :expr (if (= policing 3) 0 (if (= policing 2) theft-bps (+ drug-bps theft-bps))))
    (binding more :expr (if (> street-open 0) (/ street street-open) (- 1 0c)))
    (binding met :expr (/ (+ (- (- 10000 drug-bps) theft-bps) (* jailed-bps more)) 10000))
    (binding leaving :expr (if (= standing 1) 0 (floor (/ (+ (* held leave-bps) 5000) 10000))))
    (binding sent :expr (floor (/ (+ (* leaving sent-bps) 5000) 10000))))
  (when #t)
  (effects
    (update-node self prison/held (set held))
    (update-node self prison/members (set members))
    (update-node self prison/families (set families))
    (update-node self prison/standing (set standing))
    (update-node self prison/since (set since))
    (update-node self prison/deaths (set deaths))
    (update-node self prison/officers (set (floor (* filled paid-for))))
    (update-node self prison/taken (set (if (= standing 1) 0 (floor (* intake (* paid-for met))))))
    (update-node self prison/taken-street
      (set (if (= standing 1) 0 (floor (/ (* intake (* paid-for (* jailed-bps more))) 10000)))))
    (update-node self prison/leaving (set leaving))
    (update-node self prison/sent (set sent))
    (update-node self prison/elsewhere (set (floor (/ (+ (* sent elsewhere-bps) 5000) 10000))))
    (update-node self prison/in-transit (set moved))
    (update-node self prison/in-transit-members (set moved-members))
    (update-node self prison/moved (set 0))
    (update-node self prison/moved-members (set 0))))

; Custody. Everyone who leaves one place is counted at the next or goes home, in whole persons, so nobody is lost and
; nobody is counted twice. The prisons share out the people sent to them by one running sum, which leaves no remainder.
; The organized leave and arrive with everyone else, so moving organizers carries what they know with them, and a few
; of those who come in from the street and the courts were organized there, so organizing that was broken up can start
; again. A jail or a prison that its people hold takes nobody in: those bound for it wait on the way, and are shared
; out again.
(rule control-ratio/prison-p2-custody
  :role mechanic
  :evidence designed
  :material-basis "People go from the street to jail, from jail home or to prison, and from prison home. The same person is in one place at a time."
  :fuel 512
  (bindings
    (binding kind :field prison/kind)
    (binding standing :field prison/standing)
    (binding held :field prison/held)
    (binding members :field prison/members)
    (binding families :field prison/families)
    (binding taken :field prison/taken)
    (binding leaving :field prison/leaving)
    (binding sent :field prison/sent)
    (binding share-from :field prison/share-from)
    (binding share-to :field prison/share-to)
    (binding sent-on :expr (fold sum (nodes NodeType/PRISON) (field-of it prison/sent)))
    (binding from-elsewhere :expr (fold sum (nodes NodeType/PRISON) (field-of it prison/elsewhere)))
    (binding moved-on :expr (fold sum (nodes NodeType/PRISON) (field-of it prison/in-transit)))
    (binding members-moved :expr (fold sum (nodes NodeType/PRISON) (field-of it prison/in-transit-members)))
    (binding organized-bps :field prison/organized-bps)
    (binding members-on :expr
      (+ members-moved (floor (/ (* (+ sent-on from-elsewhere) organized-bps) 10000))))
    (binding arriving :expr (+ (+ sent-on from-elsewhere) moved-on))
    (binding bound :expr
      (if (= kind 2)
        (- (floor (/ (* arriving share-to) 10000)) (floor (/ (* arriving share-from) 10000)))
        0))
    (binding bound-members :expr
      (if (= kind 2)
        (- (floor (/ (* members-on share-to) 10000)) (floor (/ (* members-on share-from) 10000)))
        0))
    (binding arrived :expr (if (= standing 1) 0 bound))
    (binding arrived-members :expr (if (= standing 1) 0 bound-members))
    (binding staying :expr (if (> held 0) (/ (- held leaving) held) (- 0 0c))))
  (when #t)
  (effects
    (update-node self prison/moved (set (- bound arrived)))
    (update-node self prison/moved-members (set (- bound-members arrived-members)))
    (update-node self prison/arrived (set arrived))
    (update-node self prison/released (set (- leaving sent)))
    (update-node self prison/held (set (+ (- held leaving) (+ taken arrived))))
    (update-node self prison/members
      (set (+ (floor (* members staying)) (+ arrived-members (floor (/ (* taken organized-bps) 10000))))))
    (update-node self prison/families (set (floor (* families staying))))))

; Organizing. A member's hours and the hours of study sent from outside win people over, recruit-hours each, among
; those not yet in it. Against them stand the officers' hours that go to searches, transfers and isolation: these find
; a member only as often as members stand among the people held. Both are counts of meetings, as in the world abroad.
; While the people hold a prison nobody searches them, and a member gives a day instead of a visit's length; under a
; settlement nobody searches them either. How the period's organizing goes is a draw. Families win other families over
; in the same way, up to those who still visit.
(rule control-ratio/prison-p3-organizing
  :role mechanic
  :evidence designed
  :material-basis "People inside organize in the hours they can give each other and the hours others give them from outside, against the officers' hours that break organizing up."
  :fuel 768
  (bindings
    (binding held :field prison/held)
    (binding members :field prison/members)
    (binding families :field prison/families)
    (binding standing :field prison/standing)
    (binding officers :field prison/officers)
    (binding study :field prison/study-hours)
    (binding visits :field prison/family-hours)
    (binding post-hours :field prison/post-hours)
    (binding member-hours :field prison/member-hours)
    (binding rising-hours :field prison/rising-hours)
    (binding recruit-hours :field prison/recruit-hours)
    (binding search-bps :field prison/search-bps)
    (binding search-hours :field prison/search-hours)
    (binding visited-bps :field prison/visited-bps)
    (binding joined :expr (if (and (> held 0) (> held members)) (/ members held) (- 1 0c)))
    (binding given :expr (+ (* members (if (= standing 1) rising-hours member-hours)) study))
    (binding won :expr (floor (* given (/ (- 1 joined) recruit-hours))))
    (binding searching :expr
      (if (or (= standing 1) (= standing 2)) 0 (/ (* (* officers post-hours) search-bps) 10000)))
    (binding found :expr (floor (* searching (/ joined search-hours))))
    (binding left :expr (if (> members found) (- members found) 0))
    (binding steady :expr (if (> (+ left won) held) held (+ left won)))
    (binding surge :expr (if (> (+ left (* won 2)) held) held (+ left (* won 2))))
    (binding visited :expr (floor (/ (* held visited-bps) 10000)))
    (binding not-yet :expr (if (> visited families) (/ (- visited families) visited) (- 0 0c)))
    (binding families-won :expr
      (floor (* (+ (* families member-hours) visits) (/ not-yet recruit-hours)))))
  (when (and (> held 0) (or (> given 0) (> (+ families visits) 0))))
  (effects
    (update-node self prison/families (set (+ families families-won)))
    (choose :sample control-ratio/organizing-inside :slot 0
      (branch OrganizingInside/QUIET
        :mass 0.25m
        (effects (update-node self prison/members (set left))))
      (branch OrganizingInside/STEADY
        :mass 0.5m
        (effects (update-node self prison/members (set steady))))
      (branch OrganizingInside/SURGE
        :mass 0.25m
        (effects (update-node self prison/members (set surge)))))))

; The rising. It is no draw: it is settled by what each side has. A tie goes to the order, so where the officers still
; deliver everything they did when every post was filled, more people have to be organized than they can hold by force. A
; settlement holds for its term. The rule also writes the number of organized people it would take, 0 where it is more
; than are held.
; People who are alone rise as soon as that holds, often too few to keep what they take. Where the organization gives its
; hours, to study or to the families, there is a line to the outside, and with it they wait until half are organized.
(rule control-ratio/prison-p4-rising
  :role mechanic
  :evidence designed
  :material-basis "The people held rise once the organized among them, over the people the officers can hold by force, pass the part of what they need that serving time quietly still gives them."
  :fuel 256
  (bindings
    (binding period :tick)
    (binding held :field prison/held)
    (binding held-open :field prison/held-open)
    (binding posts :field prison/posts)
    (binding members :field prison/members)
    (binding officers :field prison/officers)
    (binding standing :field prison/standing)
    (binding since :field prison/since)
    (binding terms :field prison/terms-periods)
    (binding study :field prison/study-hours)
    (binding visits :field prison/family-hours)
    (binding hold-bps :field prison/hold-bps)
    (binding capacity :field prison/control-capacity)
    (binding there :expr (if (> held 0) (/ officers held) (- 0 0c)))
    (binding needed :expr (if (> held-open 0) (/ posts held-open) (- 0 0c)))
    (binding going-along :expr
      (if (< there needed) (/ there needed) (- 1 0c)))
    (binding by-force :expr (* officers capacity))
    (binding quiet :expr (or (= standing 0) (or (= standing 3) (>= period (+ since terms)))))
    (binding better-from :expr (+ (floor (* by-force going-along)) 1))
    (binding half :expr (floor (/ (+ (* held hold-bps) 9999) 10000)))
    (binding from :expr
      (if (and (> (+ study visits) 0) (> half better-from)) half better-from)))
  (when (> held 0))
  (effects
    (update-node self prison/rises-from (set (if (> from held) 0 from)))
    (guard (and (and (> members 0) (not (= standing 1)))
                (and quiet (>= members from)))
      (update-node self prison/standing (set 1))
      (update-node self prison/since (set period))
      (update-node self prison/rose-with (set members)))))

; The end of an uprising, from the period after it began. Fewer than half organized cannot hold the prison, and the
; State retakes it. Half or more hold it: the State has to send one officer for every four of them, a shift each. The
; families who come, a day each, and the hours the organization gives there are what stands in its way. Where those are
; the more, the State settles instead: it stops the searches for the settlement's term, and it lets people go until the
; officers it pays can deliver what the rest need. A prison that holds with too few outside is retaken after
; `prison/hold-periods` more.
; Retaking costs lives, as it did at Attica in 1971, where 29 of the 1,281 who took part were shot dead. The people who
; were organized are then moved to other prisons.
(rule control-ratio/prison-p5-ending
  :role mechanic
  :evidence designed
  :material-basis "Half organized inside holds the prison, and winning also takes more support outside than the force the State must send."
  :fuel 512
  (bindings
    (binding period :tick)
    (binding held :field prison/held)
    (binding held-open :field prison/held-open)
    (binding posts :field prison/posts)
    (binding members :field prison/members)
    (binding families :field prison/families)
    (binding officers :field prison/officers)
    (binding standing :field prison/standing)
    (binding since :field prison/since)
    (binding deaths :field prison/deaths)
    (binding moved :field prison/moved)
    (binding moved-members :field prison/moved-members)
    (binding study :field prison/study-hours)
    (binding visits :field prison/family-hours)
    (binding capacity :field prison/control-capacity)
    (binding hold-bps :field prison/hold-bps)
    (binding shift :field prison/shift-hours)
    (binding hold-periods :field prison/hold-periods)
    (binding death-bps :field prison/death-bps)
    (binding holds :expr (>= (* members 10000) (* held hold-bps)))
    (binding outside :expr (+ (* families shift) (+ study visits)))
    (binding force :expr (* members (/ shift capacity)))
    (binding settles :expr (and holds (> outside force)))
    (binding retaken :expr (and (not settles) (or (not holds) (> period (+ since hold-periods)))))
    (binding dead :expr (floor (/ (* members death-bps) 10000)))
    (binding a-post :expr (if (> posts 0) (/ held-open posts) (- 0 0c)))
    (binding served :expr (floor (* officers a-post)))
    (binding stay :expr (if (< served held) served held))
    (binding part :expr (if (> held 0) (/ stay held) (- 0 0c))))
  (when (and (and (= standing 1) (> period since)) (> held 0)))
  (effects
    (update-node self prison/outside-hours (set (floor outside)))
    (update-node self prison/force-hours (set (floor force)))
    (guard settles
      (update-node self prison/standing (set 2))
      (update-node self prison/since (set period))
      (update-node self prison/freed (set (- held stay)))
      (update-node self prison/held (set stay))
      (update-node self prison/members (set (floor (* members part)))))
    (guard retaken
      (update-node self prison/standing (set 3))
      (update-node self prison/since (set period))
      (update-node self prison/dead (set dead))
      (update-node self prison/deaths (set (+ deaths dead)))
      (update-node self prison/moved (set (+ moved (- members dead))))
      (update-node self prison/moved-members (set (+ moved-members (- members dead))))
      (update-node self prison/held (set (- held members)))
      (update-node self prison/members (set 0)))))
