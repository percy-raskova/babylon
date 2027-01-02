; ENGINE FIXTURE, not game content: a money field is shared between the
; people of a class and tested against another money field. A field reads as
; `real`, and money divides only by an `int`, so `floor` makes the divisor.
; A binding resolves before the guard, so the empty class needs the `if`.
(intrinsic floor :params (real) :returns int :cost 5)

(rule vitality/share-money
  :role mechanic
  :evidence derived
  :material-basis "engine fixture: money over heads, times a ratio, against money"
  :fuel 64
  (bindings
    (binding population :field social-class/population)
    (binding wealth :field social-class/wealth)
    (binding need :field social-class/need)
    (binding spendable :const vitality/spendable)
    (binding heads :expr (if (> population 0) (floor population) 0))
    (binding each :expr (if (> heads 0) (/ wealth heads) 0$))
    (binding edge :expr (* spendable each)))
  (when (> population 0))
  (effects
    (update-node self social-class/clears (set (if (>= edge need) 1 0)))
    (emit EventType/SHARE_READ (subject self) (each each) (edge edge))))
