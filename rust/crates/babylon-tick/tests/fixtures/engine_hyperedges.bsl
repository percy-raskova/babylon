; ENGINE FIXTURE, not game content: the hyperedge verbs in one pipeline.
; Reset every community, let each member add to its own communities, read the
; sums back, then multiply a class's factor by each of its communities.
(intrinsic log :params (real) :returns real :cost 40)

(rule community/a-reset
  :role mechanic :evidence derived
  :material-basis "engine fixture: one register resets every community each tick"
  :fuel 64
  (bindings (binding register :field institution/register))
  (domain NodeType/INSTITUTION)
  (when #t)
  (effects
    (for-each (hyperedges HyperedgeType/COMMUNITY)
      (update-hyperedge it community/member-count (set 0))
      (update-hyperedge it community/weight-sum (set 0)))))

(rule community/b-add
  :role mechanic :evidence derived
  :material-basis "engine fixture: each active member adds to its own communities"
  :fuel 64
  (bindings
    (binding active :field social-class/active)
    (binding weight :field social-class/weight))
  (when (= active 1))
  (effects
    (for-each (hyperedges-of self HyperedgeType/COMMUNITY)
      (update-hyperedge it community/member-count (add 1))
      (update-hyperedge it community/weight-sum (add weight)))))

(rule community/c-read
  :role mechanic :evidence derived
  :material-basis "engine fixture: the register reads the sums the members left this tick"
  :fuel 256
  (bindings (binding register :field institution/register))
  (domain NodeType/INSTITUTION)
  (when #t)
  (effects
    (for-each (hyperedges HyperedgeType/COMMUNITY)
      (guard (> (field-of it community/member-count) 0)
        (update-hyperedge it community/mean-weight
          (set (/ (field-of it community/weight-sum) (field-of it community/member-count))))
        (update-hyperedge it community/lead
          (set (if (= (field-of it community/member-count) 1) Lead/ALONE Lead/SPLIT))))
      (update-hyperedge it community/heat
        (set (* (field-of it community/heat) 0.5c))))))

(rule community/d-entropy
  :role mechanic :evidence derived
  :material-basis "engine fixture: the log intrinsic over a value written earlier in the tick"
  :fuel 256
  (bindings (binding register :field institution/register))
  (domain NodeType/INSTITUTION)
  (when #t)
  (effects
    (for-each (hyperedges HyperedgeType/COMMUNITY)
      (update-hyperedge it community/entropy-term
        (set (* (field-of it community/mean-weight)
                (log (field-of it community/mean-weight))))))))

(rule community/e-factor-reset
  :role mechanic :evidence derived
  :material-basis "engine fixture: every class starts the tick at a factor of one"
  :fuel 16
  (bindings (binding active :field social-class/active))
  (when #t)
  (effects (update-node self social-class/cost-factor (set 1))))

(rule community/f-factor-scale
  :role mechanic :evidence derived
  :material-basis "engine fixture: a class's factor is the product over its communities"
  :fuel 64
  (bindings (binding active :field social-class/active))
  (when (= active 1))
  (effects
    (for-each (hyperedges-of self HyperedgeType/COMMUNITY)
      (update-node self social-class/cost-factor
        (scale (field-of it community/factor))))))
