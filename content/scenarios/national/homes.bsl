; What a landlord decides (ADR430, carrying out H6, H7, H10 and H19 of ADR315). Each rule reads one landlord's
; own books at the end of a period and writes its decision for the next: the homes step (babylon-tick, homes)
; counts and the close collects, but no rent moves and no tenant is filed on except by these rules.

; H6. A landlord asks one step less for an empty home after a period in which more of its homes stood empty
; than people moving leaves empty, and one step more after a period in which fewer did or it turned someone away.
; One step is a hundredth. People moving leave one home in twenty empty, give or take one home (both Designed). It
; never asks less than its floor. The step up for few empty homes is ADR431's: until then a rent could only fall,
; because nobody is turned away while the county has homes standing empty.
(rule landlord/asking-rent
  :role mechanic
  :evidence designed
  :material-basis "A landlord prices from its own empty homes: it lowers what it asks when they stay empty and raises it when few of them do (the housing research of ADR315)."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding asking :field landlord/asking-rent)
    (binding floor-rent :field landlord/floor-rent)
    (binding homes :field landlord/homes)
    (binding stood-empty :field landlord/stood-empty)
    (binding turned-away :field landlord/turned-away)
    (binding lower :expr (* asking 0.99c))
    (binding higher :expr (* asking 1.01r))
    (binding wanted :expr (or (> turned-away 0) (< (+ (* 20 stood-empty) 20) homes))))
  (when (or wanted (> (* 20 stood-empty) (+ homes 20))))
  (effects
    (update-node self landlord/asking-rent
      (set (if wanted
               higher
               (if (> lower floor-rent) lower floor-rent))))))

; H7. A property company raises a tenancy to the asking rent once a year, a thirteenth of them each period. An
; owner who lets their own homes keeps the rent until the tenant leaves, and a rent falls for nobody but the next
; tenant: one tenancy in five ends in a year, one in 65 each period (Designed; an Observed count of movers comes
; with the other counties).
(rule landlord/sitting-rent
  :role mechanic
  :evidence designed
  :material-basis "A tenancy is an agreement at its own rent. A property company raises it to the market once a year; an owner of a few homes raises it for the next tenant."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding asking :field landlord/asking-rent)
    (binding sitting :field landlord/sitting-rent)
    (binding company :field landlord/company)
    (binding striking :field landlord/striking))
  (when (and (!= asking sitting) (= striking 0)))
  (effects
    (update-node self landlord/sitting-rent
      (set (if (> asking sitting)
               (+ sitting (if (= company 1) (/ (- asking sitting) 13) (/ (- asking sitting) 65)))
               (- sitting (/ (- sitting asking) 65)))))))

; H10. A property company files on every tenant behind on rent: a filing costs it less than a period's rent and
; works as collection. An owner who lets their own homes files only when the mean arrears pass what putting a
; tenant out would cost them: a period's rent, $110 in court fees for possession and the money judgment
; (Michigan's district court fee table, April 2025) and $2,500 for the removal (Detroit landlords pay $2,000 to
; $3,000: BridgeDetroit, on the 36th District Court's officers).
(rule landlord/files
  :role mechanic
  :evidence designed
  :material-basis "Eviction is first a way to collect rent. A large owner files as routine; a small one weighs the arrears against what an eviction costs."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding company :field landlord/company)
    (binding late :field landlord/late)
    (binding mean-owed :field landlord/mean-owed)
    (binding sitting :field landlord/sitting-rent))
  (when (> late 0))
  (effects
    (update-node self landlord/files
      (set (if (= company 1) 1 (if (> mean-owed (+ sitting 2610$)) 1 0))))))

; H19. A landlord gives way to a rent strike when what it has in hand no longer covers what it must pay its
; lender next. One that owes nothing outlasts the strike and leaves it to the court.
(rule landlord/gives-way
  :role mechanic
  :evidence designed
  :material-basis "A rent strike is a race between two sets of accounts. The landlord's weak point is its debt: rent withheld is not lost, but the lender must still be paid."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding striking :field landlord/striking)
    (binding cash :field landlord/cash)
    (binding mortgage-due :field landlord/mortgage-due))
  (when (and (> striking 0) (> mortgage-due cash)))
  (effects
    (update-node self landlord/gives-way (set 1))))

; ADR431. A landlord buys homes a lender took when the price asks no more than the rent they could earn has been worth
; since the opening, and no more of its own homes stand empty than people moving leaves empty. How many it takes is
; its money's to say: what it holds past what it keeps in hand.
(rule landlord/buys
  :role mechanic
  :evidence designed
  :material-basis "A landlord buys for the rent. Homes taken by lenders and counties went mostly to buyers who let them: nine purchases in ten at Wayne's sales of 2005 to 2015 were investors' (the housing research of ADR315)."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding price :field landlord/home-price)
    (binding worth :field landlord/home-worth)
    (binding for-sale :field landlord/homes-for-sale)
    (binding homes :field landlord/homes)
    (binding stood-empty :field landlord/stood-empty))
  (when (and (> for-sale 0) (<= price worth) (<= (* 20 stood-empty) (+ homes 20))))
  (effects
    (update-node self landlord/buys (set 1))))

; H14. The price of a home moves one step a period toward what the rent it could earn has been worth since the
; opening, and falls a step after a period in which homes a lender took found no buyer. One step is a hundredth (Designed): between 2000 and 2025 the
; fastest fall of Wayne's prices was 1.2 per cent a period (2008 to 2009) and the fastest rise 0.9 (2021 to 2022), by
; the federal house price index. Prices bid up on credit wait for banks.
(rule home-market/price
  :role mechanic
  :evidence designed
  :material-basis "A home is a use-value with a price. The price follows the rent the home could bring, and a glut of homes taken by lenders pulls it down."
  :fuel 256
  (anchor :after ooda)
  (bindings
    (binding price :field home-market/price)
    (binding worth :field home-market/worth)
    (binding stood-unsold :field home-market/stood-unsold)
    (binding lower :expr (* price 0.99c))
    (binding higher :expr (* price 1.01r)))
  (when (or (> stood-unsold 0) (> price worth) (< price worth)))
  (effects
    (update-node self home-market/price
      (set (if (> stood-unsold 0)
               lower
               (if (> price worth)
                   (if (> lower worth) lower worth)
                   (if (< higher worth) higher worth)))))))
