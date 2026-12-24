; The theory rules on the classes of ADR342, read on each class's own node (CLASS_BODY): a rule cannot
; take a CLASS hyperedge as its subject, so the class reading writes each class's sums to its body
; every period, fresh, and these rules read them there. Their inputs are hours only: the hours a class
; gave, on the clock and on agencies' paid visits, against the hours its wages brought back (ADR322 H1
; and H4). No rate between hours and money, and no constant.

; What a fraction of a person or an hour is cut to. The rules on hunger and on the regions abroad use it, and every
; roster that has them opens with this file; a roster declares it once.
(intrinsic floor :params (real) :returns int :cost 5)

; The fundamental theorem (content/rules/fundamental-theorem.bsl, W_c > V_c) re-framed on the class: its
; value received is the hours its wages brought back, its value produced the hours it gave. What it
; received beyond what it gave is its imperial rent, the bribe; a class that received no more has none.
; Only a labour aristocracy can carry it, since each of its members got back more hours than it gave.
(rule economics/class-fundamental-theorem
  :role mechanic
  :evidence derived
  :material-basis "A class's wages above the value it produces is imperial rent (the fundamental theorem), read in hours: the micro-hours its wages brought back beyond the micro-hours it gave on the clock and on agencies' paid visits (ADR322 H1 and H4), zero when they brought back no more. Both amounts are sums of the class's members, read fresh each period (ADR342)."
  :fuel 64
  (bindings
    (binding given :field class-body/hours-given)
    (binding commanded :field class-body/hours-commanded))
  (when #t)
  (effects
    (update-node self class-body/imperial-rent
      (set (if (> commanded given) (- commanded given) (- given given))))))
