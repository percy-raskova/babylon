; The nationalism guard and the settler program (ADR480, carrying out ADR367). The nations step (babylon-tick,
; nations) counts who belongs to each nation and what its people did; these rules, at the end of a period, say
; what that means. No rule here moves a household to a corner.

; The guard. Lenin's two duties (The Right of Nations to Self-Determination, 1914, chapter 4): "Insofar as the
; bourgeoisie of the oppressed nation fights the oppressor, we are always, in every case, and more strongly than
; anyone else, in favour ... But insofar as the bourgeoisie of the oppressed nation stands for its own bourgeois
; nationalism, we stand against." So an oppressed nation's hours count by what they are spent against, whatever
; the class or the programme of those who spend them, and nothing counts because it is national.
(rule nation/insofar-as
  :role mechanic
  :evidence designed
  :material-basis "National liberation is counted by what is done to the oppressor, not by who does it (Lenin 1914; R1.1 of ADR367): the hours an oppressed nation's people spent against the police and the State, their landlords and their employers, and no others."
  :fuel 64
  (anchor :after ooda)
  (bindings
    (binding oppressed :field nation-body/oppressed)
    (binding against :field nation-body/hours-against))
  (when #t)
  (effects
    (update-node self nation-body/liberation-hours
      (set (if (= oppressed 1) against 0)))))

; The settler program. When a region abroad has broken away and the classes at home draw less imperial rent than
; they did in its last open period, the order makes the loss good to the Settler nation out of the relief of
; everyone it holds down: each period the program takes one step more of it, until it has all of it. Once the rent
; is back it gives a step back. It prints no money and it has victims (the Director, 24 December 2026: "Build it as
; designed"). A step is a tenth (Designed, Amendment AO, with its three grounds in the scenario's [nations] table).
(rule nation/settler-program
  :role mechanic
  :evidence designed
  :material-basis "The fascist offer is a public program that pays the Settler nation (R2 of ADR367) when imperial rent falls, out of what oppressed nations and migrants were owed: a transfer from the colonized to the settlers, not new money."
  :fuel 512
  (anchor :after ooda)
  (bindings
    (binding cut :field settler-program/cut-bps)
    (binding step :field settler-program/step-bps)
    (binding rent :field settler-program/rent)
    (binding lost :field settler-program/lost-rent))
  (when #t)
  (effects
    (update-node self settler-program/cut-bps
      (set (if (> lost rent)
               (if (< (+ cut step) 10000) (+ cut step) 10000)
               (if (> cut step) (- cut step) 0))))))

; The county's contracts (ADR484). Pressed hard enough, the county answers the oppressed nations with contracts for the
; owners among them, out of what it pays its police: it buys them, and not the movement. Fanon saw the same thing after
; independence: "the transfer into native hands of those unfair advantages" (The Wretched of the Earth, 1961,
; "The Pitfalls of National Consciousness"). What the owners win counts with the order and never as national
; liberation, Lenin's second duty (R1.2 of ADR367). The part of the force's pay put aside follows the hours spent
; against the order, as a part of the hours the force is paid for, a step a period, up to a most. A step and the most
; are Designed (Amendment AO, with their three grounds in the scenario's [nations.council] table).
(rule nation/set-aside
  :role mechanic
  :evidence designed
  :material-basis "A county pressed by oppressed nations buys off their owners with contracts, out of its police's pay (R1.2 of ADR367): integration for a few in place of force against all."
  :fuel 512
  (anchor :after ooda)
  (bindings
    (binding pressure :field owners-council/pressure)
    (binding force :field owners-council/force-hours)
    (binding aside :field owners-council/set-aside-bps)
    (binding step :field owners-council/step-bps)
    (binding most :field owners-council/most-bps))
  (when (> force 0))
  (effects
    (update-node self owners-council/set-aside-bps
      (set (if (>= (* pressure 10000) (* (+ aside step) force))
               (if (< (+ aside step) most) (+ aside step) most)
               (if (< (* pressure 10000) (* aside force))
                   (if (> aside step) (- aside step) 0)
                   aside))))))
