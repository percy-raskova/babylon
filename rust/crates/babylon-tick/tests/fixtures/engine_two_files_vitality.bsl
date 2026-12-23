; ENGINE FIXTURE, not game content: the file whose phase runs first. Its rule
; id sorts last by bytes, so byte order alone would run it second.
(rule vitality/z-spend
  :role mechanic
  :evidence derived
  :material-basis "engine fixture: an active class pays its need from its wealth"
  :fuel 64
  (bindings
    (binding active :field social-class/active)
    (binding wealth :field social-class/wealth)
    (binding need :const vitality/need))
  (when (= active 1))
  (effects
    (update-node self social-class/wealth (sub need))
    (emit EventType/NEED_PAID (subject self) (wealth-before wealth))))
