; Hunger (ADR393). Who dies when a household's food falls short. The Director ruled its form: the deaths are the
; part of the class that fails to clear subsistence, read off how the class shares, and never a curve (ADR191 R3);
; and the biological floor alone kills (ADR210 R13). The biological floor of the live game is food.
;
; THE FLOOR. A starved body at rest burns 964 kcal a day where it burned 1,595 fed (the men of the Minnesota
; experiment, 1944 to 1945; United Nations University). The least that people who aren't bedridden burn is 1.40 times
; the resting body's, and a moderately active person's need is 1.85 times (UN food agency). So a person lives on for
; good at 964 / 1,595 x 1.40 / 1.85 of a normal need, 457 parts in 1,000, and below it the body runs down.
;
; THE BODY. With no food at all it lasts as long as the ten hunger strikers did who died in the north of Ireland in
; 1981: 46, 59, 60, 61, 61, 61, 62, 66, 71 and 73 days (CAIN, Ulster University). With some food, but less than the
; floor, the days count in proportion to what is missing. Food above the floor gives them back in the same way,
; which is Designed: no published figure gives how fast.
;
; THE SHARING. Food isn't shared evenly inside a class. The UN food agency spreads it over a population on a lognormal
; curve and publishes who falls under it; household/food-spread-bps is that spread, solved from the agency's figure
; for the regions abroad where it publishes one, and 800 of 10,000 where a household carries none, the most that the
; agency's "under 2.5%" allows. A class is cut here into sixteen ranks from its poorest: 1, 2, 4, 8, 15, 30, 60, 130, 250, 500, 800,
; 1,200, 1,500, 1,500, 2,000 and 2,000 of every 10,000 persons, finer where hunger bites first. The number beside each
; rank's share is its place on the normal curve, in ten-thousandths. The ranks' food always adds up to what came.
;
; household/food-short-bps is what the last close left: the part of the household's food need that went unmet. For
; each rank the rule remembers the days its hunger has run (household/hunger-days-NN) and, of every ten persons, how many
; are left (household/hunger-left-NN), since each ten hold one of each of the strikers. A rank whose days are all given
; back counts ten again: the living are ranked anew. The close of this period buries household/starved. A household
; that never went this hungry carries none of these.
(intrinsic exp :params (real) :returns real :cost 40)
(intrinsic floor :params (real) :returns int :cost 5)

(rule vitality/hunger
  :role mechanic
  :evidence derived
  :material-basis "A class shares its food unevenly, by the UN food agency's spread, so its poorest ranks fall under what a starved body burns first. A rank under that floor runs down in proportion, and with nothing it lasts as the ten hunger strikers of 1981 did. The persons whose days run out have starved: a count of who fails to clear subsistence, with no curve of deaths (ADR191 R3; ADR210 R13)."
  :fuel 2400
  (bindings
    (binding persons :field household/living-persons :optional :default 0)
    (binding short :field household/food-short-bps :optional :default 0)
    (binding spread-bps :field household/food-spread-bps :optional :default 800)
    (binding buried :field household/starved :optional :default 0)
    (binding days-01 :field household/hunger-days-01 :optional :default 0)
    (binding days-02 :field household/hunger-days-02 :optional :default 0)
    (binding days-03 :field household/hunger-days-03 :optional :default 0)
    (binding days-04 :field household/hunger-days-04 :optional :default 0)
    (binding days-05 :field household/hunger-days-05 :optional :default 0)
    (binding days-06 :field household/hunger-days-06 :optional :default 0)
    (binding days-07 :field household/hunger-days-07 :optional :default 0)
    (binding days-08 :field household/hunger-days-08 :optional :default 0)
    (binding days-09 :field household/hunger-days-09 :optional :default 0)
    (binding days-10 :field household/hunger-days-10 :optional :default 0)
    (binding days-11 :field household/hunger-days-11 :optional :default 0)
    (binding days-12 :field household/hunger-days-12 :optional :default 0)
    (binding days-13 :field household/hunger-days-13 :optional :default 0)
    (binding days-14 :field household/hunger-days-14 :optional :default 0)
    (binding days-15 :field household/hunger-days-15 :optional :default 0)
    (binding days-16 :field household/hunger-days-16 :optional :default 0)
    (binding left-01 :field household/hunger-left-01 :optional :default 10)
    (binding left-02 :field household/hunger-left-02 :optional :default 10)
    (binding left-03 :field household/hunger-left-03 :optional :default 10)
    (binding left-04 :field household/hunger-left-04 :optional :default 10)
    (binding left-05 :field household/hunger-left-05 :optional :default 10)
    (binding left-06 :field household/hunger-left-06 :optional :default 10)
    (binding left-07 :field household/hunger-left-07 :optional :default 10)
    (binding left-08 :field household/hunger-left-08 :optional :default 10)
    (binding left-09 :field household/hunger-left-09 :optional :default 10)
    (binding left-10 :field household/hunger-left-10 :optional :default 10)
    (binding left-11 :field household/hunger-left-11 :optional :default 10)
    (binding left-12 :field household/hunger-left-12 :optional :default 10)
    (binding left-13 :field household/hunger-left-13 :optional :default 10)
    (binding left-14 :field household/hunger-left-14 :optional :default 10)
    (binding left-15 :field household/hunger-left-15 :optional :default 10)
    (binding left-16 :field household/hunger-left-16 :optional :default 10)
    (binding bare-life :expr 0.457c)
    (binding spread :expr (* spread-bps 0.0001c))
    (binding even :expr (/ (* spread spread) 2))
    ; What a person of each rank gets for each meal of an even share.
    (binding share-01 :expr (exp (- (* spread (* -39585 0.0001c)) even)))
    (binding share-02 :expr (exp (- (* spread (* -35512 0.0001c)) even)))
    (binding share-03 :expr (exp (- (* spread (* -32978 0.0001c)) even)))
    (binding share-04 :expr (exp (- (* spread (* -30681 0.0001c)) even)))
    (binding share-05 :expr (exp (- (* spread (* -28463 0.0001c)) even)))
    (binding share-06 :expr (exp (- (* spread (* -26179 0.0001c)) even)))
    (binding share-07 :expr (exp (- (* spread (* -23718 0.0001c)) even)))
    (binding share-08 :expr (exp (- (* spread (* -20932 0.0001c)) even)))
    (binding share-09 :expr (exp (- (* spread (* -17876 0.0001c)) even)))
    (binding share-10 :expr (exp (- (* spread (* -14473 0.0001c)) even)))
    (binding share-11 :expr (exp (- (* spread (* -10863 0.0001c)) even)))
    (binding share-12 :expr (exp (- (* spread (* -7108 0.0001c)) even)))
    (binding share-13 :expr (exp (- (* spread (* -3207 0.0001c)) even)))
    (binding share-14 :expr (exp (- (* spread (* 631 0.0001c)) even)))
    (binding share-15 :expr (exp (- (* spread (* 5319 0.0001c)) even)))
    (binding share-16 :expr (exp (- (* spread (* 13998 0.0001c)) even)))
    ; The living, in persons of 100,000 when nobody has starved, and the shares they hold between them.
    (binding living :expr
      (+ (+ (* 1 left-01) (+ (* 2 left-02) (+ (* 4 left-03) (* 8 left-04))))
      (+ (+ (* 15 left-05) (+ (* 30 left-06) (+ (* 60 left-07) (* 130 left-08))))
      (+ (+ (* 250 left-09) (+ (* 500 left-10) (+ (* 800 left-11) (* 1200 left-12))))
         (+ (* 1500 left-13) (+ (* 1500 left-14) (+ (* 2000 left-15) (* 2000 left-16))))))))
    (binding held :expr
      (+ (+ (* (* 1 left-01) share-01) (+ (* (* 2 left-02) share-02) (+ (* (* 4 left-03) share-03) (* (* 8 left-04) share-04))))
      (+ (+ (* (* 15 left-05) share-05) (+ (* (* 30 left-06) share-06) (+ (* (* 60 left-07) share-07) (* (* 130 left-08) share-08))))
      (+ (+ (* (* 250 left-09) share-09) (+ (* (* 500 left-10) share-10) (+ (* (* 800 left-11) share-11) (* (* 1200 left-12) share-12))))
         (+ (* (* 1500 left-13) share-13) (+ (* (* 1500 left-14) share-14) (+ (* (* 2000 left-15) share-15) (* (* 2000 left-16) share-16))))))))
    (binding even-meal :expr (if (> held 0) (* (* (- 10000 short) 0.0001c) (/ living held)) 0))
    ; What each rank ate of its need, and the days that takes off the body or gives back over the four weeks.
    (binding ate-01 :expr (* even-meal share-01))
    (binding ate-02 :expr (* even-meal share-02))
    (binding ate-03 :expr (* even-meal share-03))
    (binding ate-04 :expr (* even-meal share-04))
    (binding ate-05 :expr (* even-meal share-05))
    (binding ate-06 :expr (* even-meal share-06))
    (binding ate-07 :expr (* even-meal share-07))
    (binding ate-08 :expr (* even-meal share-08))
    (binding ate-09 :expr (* even-meal share-09))
    (binding ate-10 :expr (* even-meal share-10))
    (binding ate-11 :expr (* even-meal share-11))
    (binding ate-12 :expr (* even-meal share-12))
    (binding ate-13 :expr (* even-meal share-13))
    (binding ate-14 :expr (* even-meal share-14))
    (binding ate-15 :expr (* even-meal share-15))
    (binding ate-16 :expr (* even-meal share-16))
    (binding run-01 :expr (+ days-01 (if (< ate-01 bare-life) (* 28 (- 1 (/ ate-01 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-01 1) ate-01 1) bare-life) (- 1 bare-life)))))))
    (binding run-02 :expr (+ days-02 (if (< ate-02 bare-life) (* 28 (- 1 (/ ate-02 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-02 1) ate-02 1) bare-life) (- 1 bare-life)))))))
    (binding run-03 :expr (+ days-03 (if (< ate-03 bare-life) (* 28 (- 1 (/ ate-03 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-03 1) ate-03 1) bare-life) (- 1 bare-life)))))))
    (binding run-04 :expr (+ days-04 (if (< ate-04 bare-life) (* 28 (- 1 (/ ate-04 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-04 1) ate-04 1) bare-life) (- 1 bare-life)))))))
    (binding run-05 :expr (+ days-05 (if (< ate-05 bare-life) (* 28 (- 1 (/ ate-05 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-05 1) ate-05 1) bare-life) (- 1 bare-life)))))))
    (binding run-06 :expr (+ days-06 (if (< ate-06 bare-life) (* 28 (- 1 (/ ate-06 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-06 1) ate-06 1) bare-life) (- 1 bare-life)))))))
    (binding run-07 :expr (+ days-07 (if (< ate-07 bare-life) (* 28 (- 1 (/ ate-07 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-07 1) ate-07 1) bare-life) (- 1 bare-life)))))))
    (binding run-08 :expr (+ days-08 (if (< ate-08 bare-life) (* 28 (- 1 (/ ate-08 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-08 1) ate-08 1) bare-life) (- 1 bare-life)))))))
    (binding run-09 :expr (+ days-09 (if (< ate-09 bare-life) (* 28 (- 1 (/ ate-09 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-09 1) ate-09 1) bare-life) (- 1 bare-life)))))))
    (binding run-10 :expr (+ days-10 (if (< ate-10 bare-life) (* 28 (- 1 (/ ate-10 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-10 1) ate-10 1) bare-life) (- 1 bare-life)))))))
    (binding run-11 :expr (+ days-11 (if (< ate-11 bare-life) (* 28 (- 1 (/ ate-11 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-11 1) ate-11 1) bare-life) (- 1 bare-life)))))))
    (binding run-12 :expr (+ days-12 (if (< ate-12 bare-life) (* 28 (- 1 (/ ate-12 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-12 1) ate-12 1) bare-life) (- 1 bare-life)))))))
    (binding run-13 :expr (+ days-13 (if (< ate-13 bare-life) (* 28 (- 1 (/ ate-13 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-13 1) ate-13 1) bare-life) (- 1 bare-life)))))))
    (binding run-14 :expr (+ days-14 (if (< ate-14 bare-life) (* 28 (- 1 (/ ate-14 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-14 1) ate-14 1) bare-life) (- 1 bare-life)))))))
    (binding run-15 :expr (+ days-15 (if (< ate-15 bare-life) (* 28 (- 1 (/ ate-15 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-15 1) ate-15 1) bare-life) (- 1 bare-life)))))))
    (binding run-16 :expr (+ days-16 (if (< ate-16 bare-life) (* 28 (- 1 (/ ate-16 bare-life)))
      (- 0 (* 28 (/ (- (if (< ate-16 1) ate-16 1) bare-life) (- 1 bare-life)))))))
    (binding now-01 :expr (if (< run-01 0) 0 (if (< run-01 73) run-01 73)))
    (binding now-02 :expr (if (< run-02 0) 0 (if (< run-02 73) run-02 73)))
    (binding now-03 :expr (if (< run-03 0) 0 (if (< run-03 73) run-03 73)))
    (binding now-04 :expr (if (< run-04 0) 0 (if (< run-04 73) run-04 73)))
    (binding now-05 :expr (if (< run-05 0) 0 (if (< run-05 73) run-05 73)))
    (binding now-06 :expr (if (< run-06 0) 0 (if (< run-06 73) run-06 73)))
    (binding now-07 :expr (if (< run-07 0) 0 (if (< run-07 73) run-07 73)))
    (binding now-08 :expr (if (< run-08 0) 0 (if (< run-08 73) run-08 73)))
    (binding now-09 :expr (if (< run-09 0) 0 (if (< run-09 73) run-09 73)))
    (binding now-10 :expr (if (< run-10 0) 0 (if (< run-10 73) run-10 73)))
    (binding now-11 :expr (if (< run-11 0) 0 (if (< run-11 73) run-11 73)))
    (binding now-12 :expr (if (< run-12 0) 0 (if (< run-12 73) run-12 73)))
    (binding now-13 :expr (if (< run-13 0) 0 (if (< run-13 73) run-13 73)))
    (binding now-14 :expr (if (< run-14 0) 0 (if (< run-14 73) run-14 73)))
    (binding now-15 :expr (if (< run-15 0) 0 (if (< run-15 73) run-15 73)))
    (binding now-16 :expr (if (< run-16 0) 0 (if (< run-16 73) run-16 73)))
    ; Of ten persons, those whose body outlasts these days, and never more than were left.
    (binding last-01 :expr (if (< now-01 46) 10 (if (< now-01 59) 9 (if (< now-01 60) 8 (if (< now-01 61) 7
      (if (< now-01 62) 4 (if (< now-01 66) 3 (if (< now-01 71) 2 (if (< now-01 73) 1 0)))))))))
    (binding last-02 :expr (if (< now-02 46) 10 (if (< now-02 59) 9 (if (< now-02 60) 8 (if (< now-02 61) 7
      (if (< now-02 62) 4 (if (< now-02 66) 3 (if (< now-02 71) 2 (if (< now-02 73) 1 0)))))))))
    (binding last-03 :expr (if (< now-03 46) 10 (if (< now-03 59) 9 (if (< now-03 60) 8 (if (< now-03 61) 7
      (if (< now-03 62) 4 (if (< now-03 66) 3 (if (< now-03 71) 2 (if (< now-03 73) 1 0)))))))))
    (binding last-04 :expr (if (< now-04 46) 10 (if (< now-04 59) 9 (if (< now-04 60) 8 (if (< now-04 61) 7
      (if (< now-04 62) 4 (if (< now-04 66) 3 (if (< now-04 71) 2 (if (< now-04 73) 1 0)))))))))
    (binding last-05 :expr (if (< now-05 46) 10 (if (< now-05 59) 9 (if (< now-05 60) 8 (if (< now-05 61) 7
      (if (< now-05 62) 4 (if (< now-05 66) 3 (if (< now-05 71) 2 (if (< now-05 73) 1 0)))))))))
    (binding last-06 :expr (if (< now-06 46) 10 (if (< now-06 59) 9 (if (< now-06 60) 8 (if (< now-06 61) 7
      (if (< now-06 62) 4 (if (< now-06 66) 3 (if (< now-06 71) 2 (if (< now-06 73) 1 0)))))))))
    (binding last-07 :expr (if (< now-07 46) 10 (if (< now-07 59) 9 (if (< now-07 60) 8 (if (< now-07 61) 7
      (if (< now-07 62) 4 (if (< now-07 66) 3 (if (< now-07 71) 2 (if (< now-07 73) 1 0)))))))))
    (binding last-08 :expr (if (< now-08 46) 10 (if (< now-08 59) 9 (if (< now-08 60) 8 (if (< now-08 61) 7
      (if (< now-08 62) 4 (if (< now-08 66) 3 (if (< now-08 71) 2 (if (< now-08 73) 1 0)))))))))
    (binding last-09 :expr (if (< now-09 46) 10 (if (< now-09 59) 9 (if (< now-09 60) 8 (if (< now-09 61) 7
      (if (< now-09 62) 4 (if (< now-09 66) 3 (if (< now-09 71) 2 (if (< now-09 73) 1 0)))))))))
    (binding last-10 :expr (if (< now-10 46) 10 (if (< now-10 59) 9 (if (< now-10 60) 8 (if (< now-10 61) 7
      (if (< now-10 62) 4 (if (< now-10 66) 3 (if (< now-10 71) 2 (if (< now-10 73) 1 0)))))))))
    (binding last-11 :expr (if (< now-11 46) 10 (if (< now-11 59) 9 (if (< now-11 60) 8 (if (< now-11 61) 7
      (if (< now-11 62) 4 (if (< now-11 66) 3 (if (< now-11 71) 2 (if (< now-11 73) 1 0)))))))))
    (binding last-12 :expr (if (< now-12 46) 10 (if (< now-12 59) 9 (if (< now-12 60) 8 (if (< now-12 61) 7
      (if (< now-12 62) 4 (if (< now-12 66) 3 (if (< now-12 71) 2 (if (< now-12 73) 1 0)))))))))
    (binding last-13 :expr (if (< now-13 46) 10 (if (< now-13 59) 9 (if (< now-13 60) 8 (if (< now-13 61) 7
      (if (< now-13 62) 4 (if (< now-13 66) 3 (if (< now-13 71) 2 (if (< now-13 73) 1 0)))))))))
    (binding last-14 :expr (if (< now-14 46) 10 (if (< now-14 59) 9 (if (< now-14 60) 8 (if (< now-14 61) 7
      (if (< now-14 62) 4 (if (< now-14 66) 3 (if (< now-14 71) 2 (if (< now-14 73) 1 0)))))))))
    (binding last-15 :expr (if (< now-15 46) 10 (if (< now-15 59) 9 (if (< now-15 60) 8 (if (< now-15 61) 7
      (if (< now-15 62) 4 (if (< now-15 66) 3 (if (< now-15 71) 2 (if (< now-15 73) 1 0)))))))))
    (binding last-16 :expr (if (< now-16 46) 10 (if (< now-16 59) 9 (if (< now-16 60) 8 (if (< now-16 61) 7
      (if (< now-16 62) 4 (if (< now-16 66) 3 (if (< now-16 71) 2 (if (< now-16 73) 1 0)))))))))
    (binding stay-01 :expr (if (< last-01 left-01) last-01 left-01))
    (binding stay-02 :expr (if (< last-02 left-02) last-02 left-02))
    (binding stay-03 :expr (if (< last-03 left-03) last-03 left-03))
    (binding stay-04 :expr (if (< last-04 left-04) last-04 left-04))
    (binding stay-05 :expr (if (< last-05 left-05) last-05 left-05))
    (binding stay-06 :expr (if (< last-06 left-06) last-06 left-06))
    (binding stay-07 :expr (if (< last-07 left-07) last-07 left-07))
    (binding stay-08 :expr (if (< last-08 left-08) last-08 left-08))
    (binding stay-09 :expr (if (< last-09 left-09) last-09 left-09))
    (binding stay-10 :expr (if (< last-10 left-10) last-10 left-10))
    (binding stay-11 :expr (if (< last-11 left-11) last-11 left-11))
    (binding stay-12 :expr (if (< last-12 left-12) last-12 left-12))
    (binding stay-13 :expr (if (< last-13 left-13) last-13 left-13))
    (binding stay-14 :expr (if (< last-14 left-14) last-14 left-14))
    (binding stay-15 :expr (if (< last-15 left-15) last-15 left-15))
    (binding stay-16 :expr (if (< last-16 left-16) last-16 left-16))
    (binding remain :expr
      (+ (+ (* 1 stay-01) (+ (* 2 stay-02) (+ (* 4 stay-03) (* 8 stay-04))))
      (+ (+ (* 15 stay-05) (+ (* 30 stay-06) (+ (* 60 stay-07) (* 130 stay-08))))
      (+ (+ (* 250 stay-09) (+ (* 500 stay-10) (+ (* 800 stay-11) (* 1200 stay-12))))
         (+ (* 1500 stay-13) (+ (* 1500 stay-14) (+ (* 2000 stay-15) (* 2000 stay-16))))))))
    (binding starving :expr (if (> living 0) (floor (+ (* persons (/ (- living remain) (* living 1c))) 0.5c)) 0)))
  ; The first rank is always the hungriest.
  (when (or (> now-01 0) (or (> days-01 0) (> buried 0))))
  (effects
    (update-node self household/starved (set starving))
    (update-node self household/hunger-days-01 (set now-01))
    (update-node self household/hunger-days-02 (set now-02))
    (update-node self household/hunger-days-03 (set now-03))
    (update-node self household/hunger-days-04 (set now-04))
    (update-node self household/hunger-days-05 (set now-05))
    (update-node self household/hunger-days-06 (set now-06))
    (update-node self household/hunger-days-07 (set now-07))
    (update-node self household/hunger-days-08 (set now-08))
    (update-node self household/hunger-days-09 (set now-09))
    (update-node self household/hunger-days-10 (set now-10))
    (update-node self household/hunger-days-11 (set now-11))
    (update-node self household/hunger-days-12 (set now-12))
    (update-node self household/hunger-days-13 (set now-13))
    (update-node self household/hunger-days-14 (set now-14))
    (update-node self household/hunger-days-15 (set now-15))
    (update-node self household/hunger-days-16 (set now-16))
    (update-node self household/hunger-left-01 (set (if (> now-01 0) stay-01 10)))
    (update-node self household/hunger-left-02 (set (if (> now-02 0) stay-02 10)))
    (update-node self household/hunger-left-03 (set (if (> now-03 0) stay-03 10)))
    (update-node self household/hunger-left-04 (set (if (> now-04 0) stay-04 10)))
    (update-node self household/hunger-left-05 (set (if (> now-05 0) stay-05 10)))
    (update-node self household/hunger-left-06 (set (if (> now-06 0) stay-06 10)))
    (update-node self household/hunger-left-07 (set (if (> now-07 0) stay-07 10)))
    (update-node self household/hunger-left-08 (set (if (> now-08 0) stay-08 10)))
    (update-node self household/hunger-left-09 (set (if (> now-09 0) stay-09 10)))
    (update-node self household/hunger-left-10 (set (if (> now-10 0) stay-10 10)))
    (update-node self household/hunger-left-11 (set (if (> now-11 0) stay-11 10)))
    (update-node self household/hunger-left-12 (set (if (> now-12 0) stay-12 10)))
    (update-node self household/hunger-left-13 (set (if (> now-13 0) stay-13 10)))
    (update-node self household/hunger-left-14 (set (if (> now-14 0) stay-14 10)))
    (update-node self household/hunger-left-15 (set (if (> now-15 0) stay-15 10)))
    (update-node self household/hunger-left-16 (set (if (> now-16 0) stay-16 10)))))
