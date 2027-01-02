; The street economy (ADR490): who turns to it, and what is spent there. Each rule reads what a household group was
; paid, paid out and needs in the period that closes, and writes its decision for the next. The street step
; (babylon-tick, street) counts and the close moves the money. No rule here reads a trait, a nation or a place: people
; go to the street because they go short.

; What a group's people who go short lack, in dollars. Two readings, and the larger one stands. The group's money may
; not cover what its needs and its rent cost. Or it does, and those of it whom no wage reaches have only the part of
; that money that is no wage, which goes to them first: those who look for work and those whom the labour market shuts
; out, most of them kept from work by a disability. The rule reads what they lack and not who they are, so a dollar that
; a disabled person lacks turns into the street as anybody else's does (Designed, ADR490 R8). What the street brought is not money the group was paid, so living by
; it never reads as being provided for. What a group has put by is left out: it is held by those of the group who had
; more than they needed, and a group's sums do not say who. A household outside the place's street economy has no such
; figures (paid is -1).
(rule street/goes-short
  :role mechanic
  :evidence derived
  :material-basis "People shut out of steady wages live by what is left: relief, and when relief falls short, the street. The lumpen proletariat is defined by exclusion from the labor market, not by crime (the Director, 2026-12-24)."
  :fuel 320
  (anchor :after ooda)
  (bindings
    (binding needs :field household/needs-cost :optional :default 0)
    (binding rent :field household/rent-paid :optional :default 0)
    (binding paid :field household/paid :optional :default -1)
    (binding unearned :field household/unearned :optional :default 0)
    (binding looking :field household/looking :optional :default 0)
    (binding workforce :field household/workforce :optional :default 0)
    (binding shut-out :field household/shut-out :optional :default 0)
    (binding before :field household/goes-short :optional :default 0)
    (binding costs :expr (+ needs rent))
    (binding all-lack :expr (- costs paid))
    (binding no-wage :expr (+ looking shut-out))
    (binding adults :expr (+ workforce shut-out))
    (binding without-wages :expr (if (> adults 0) (/ (* 1c no-wage) adults) 0c))
    (binding they-lack :expr (- (* costs without-wages) unearned))
    (binding lack :expr (if (> all-lack they-lack) all-lack they-lack)))
  (when (and (>= paid 0) (or (> lack 0) (> before 0))))
  (effects
    (update-node self household/goes-short (set (if (> lack 0) lack 0)))))

; What a group spends on drugs: a hundredth of what it is paid (Designed). (1) Gameplay: the street has room for only as
; many sellers as buyers can pay, so it shrinks when wages do, and those it leaves out take what they need. (2) Realism:
; people in the United States spent $98 billion in 2016 on cocaine, heroin and meth (RAND, RR3140, less cannabis), about
; $41 million a period for a county of Wayne's size, and its people are paid about $4.1 billion a period. (3) Effort:
; heavy users spend most of it and are poorer than most, which needs people the groups do not tell apart.
(rule street/spending
  :role mechanic
  :evidence designed
  :material-basis "The trade lives on its buyers' money: it makes no value, and what is spent there is spent nowhere else."
  :fuel 128
  (anchor :after ooda)
  (bindings
    (binding paid :field household/paid :optional :default 0)
    (binding before :field household/street-spending :optional :default 0))
  (when (or (> paid 0) (> before 0)))
  (effects
    (update-node self household/street-spending (set (* paid 0.01c)))))
