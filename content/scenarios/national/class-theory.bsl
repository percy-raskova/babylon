; The theory rules on the classes of ADR342, read on each class's own node (CLASS_BODY): a rule cannot
; take a CLASS hyperedge as its subject, so the class reading writes each class's sums to its body
; every period, fresh, and these rules read them there. Their inputs are hours only: the hours a class
; gave, on the clock and on agencies' paid visits, against the hours its wages brought back (ADR322 H1
; and H4). No rate between hours and money, and no constant.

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

; The rate of profit (Capital III, parts 1 and 3), read in hours of work on each of capital's own nodes
; (CAPITAL_BODY). The capital reading writes the sums; this rule says what they come to. Surplus value is
; the hours worked beyond the hours the wages brought back, s = L - v. The rate of profit sets it against
; the capital advanced, r = s / (K + v); the composition of capital is K / v and the rate of exploitation
; s / v, so r = (s / v) / (K / v + 1): machines in place of workers press r down through K / v, and a
; harder exploitation of those left holds it up through s / v. Nothing here sets, bounds or aims at a
; rate. In a country whose wages bring back more hours than its workers give, s and r fall below zero: its
; profits are made of hours worked elsewhere.
; The jobs machines took are the hours the period's goods would have needed at the opening's technique
; beyond the hours they needed, over the hours a job is on the clock now.
; A body with no capital and no wages this period has no rate, and reads zero.
(rule economics/rate-of-profit
  :role mechanic
  :evidence derived
  :material-basis "The rate of profit is surplus value over the capital advanced (Capital III, chapters 2 and 13), read in hours of work: the hours worked beyond the hours the wages brought back, over the hours held as machines and stock and the hours the wages brought back. All are sums of the period's recorded labour over the workplaces that make goods (ADR396); the rate is read and never set."
  :fuel 512
  (bindings
    (binding worked :field capital-body/hours-worked)
    (binding paid :field capital-body/hours-paid)
    (binding advanced :field capital-body/hours-advanced)
    (binding attended :field capital-body/hours-attended)
    (binding replaced :field capital-body/hours-replaced)
    (binding people :field capital-body/people)
    (binding read :field capital-body/periods-read)
    (binding rate-last :field capital-body/profit-rate)
    (binding composition-last :field capital-body/composition)
    (binding exploitation-last :field capital-body/exploitation)
    (binding jobs-last :field capital-body/jobs-replaced)
    (binding rate-first :field capital-body/profit-rate-first)
    (binding composition-first :field capital-body/composition-first)
    (binding exploitation-first :field capital-body/exploitation-first)
    (binding surplus :expr (- worked paid))
    (binding rate :expr
      (if (> (+ advanced paid) 0) (/ (- worked paid) (+ advanced paid)) (- rate-last rate-last)))
    (binding composition :expr
      (if (> paid 0) (/ advanced paid) (- composition-last composition-last)))
    (binding exploitation :expr
      (if (> paid 0) (/ (- worked paid) paid) (- exploitation-last exploitation-last)))
    (binding jobs :expr
      (if (> attended 0) (* replaced (/ people attended)) (- replaced replaced))))
  (when #t)
  (effects
    (update-node self capital-body/surplus-hours (set surplus))
    (update-node self capital-body/profit-rate (set rate))
    (update-node self capital-body/composition (set composition))
    (update-node self capital-body/exploitation (set exploitation))
    (update-node self capital-body/jobs-replaced (set jobs))
    (update-node self capital-body/profit-rate-before (set rate-last))
    (update-node self capital-body/composition-before (set composition-last))
    (update-node self capital-body/exploitation-before (set exploitation-last))
    (update-node self capital-body/jobs-replaced-before (set jobs-last))
    (update-node self capital-body/profit-rate-first (set (if (= read 0) rate rate-first)))
    (update-node self capital-body/composition-first (set (if (= read 0) composition composition-first)))
    (update-node self capital-body/exploitation-first (set (if (= read 0) exploitation exploitation-first)))
    (update-node self capital-body/periods-read (set (+ read 1)))))
