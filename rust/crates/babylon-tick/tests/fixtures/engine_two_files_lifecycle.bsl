; ENGINE FIXTURE, not game content: the file whose phase runs second. It
; declares the content set's only intrinsic, and its division sits behind the
; branch of an `if` that `bare` does not take.
(intrinsic floor :params (real) :returns int :cost 5)

(rule lifecycle/a-grow
  :role mechanic
  :evidence derived
  :material-basis "engine fixture: a place's stock grows and is shared between its hands"
  :fuel 128
  (bindings
    (binding stock :field territory/stock)
    (binding hands :field territory/hands)
    (binding rate :const lifecycle/growth-rate)
    (binding grown :expr (+ stock (* stock rate)))
    (binding per-hand :expr (if (> hands 0) (/ grown hands) (- 0 0c))))
  (effects
    (update-node self territory/stock (set grown))
    (update-node self territory/whole-stock (set (floor grown)))
    (update-node self territory/stock-per-hand (set per-hand))))
