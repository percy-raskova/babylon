+++
date = "2026-12-18"
topics = ["bsl", "cards"]
how = "typed"
said = ["if we consider of Babylon as a state machine, and then BSL is like functions and mappings that go onto the state machine to transform the state machine, I want to make sure that like our cards hit all the BSL", "All possible states of the board can be reached by these operations. Make it like a real rigorous system.", "Yes, send it to the build"]
where = "Director, 2026-12-18, interview"
ledger = "1"
+++
# Babylon is a state machine and BSL is its set of operations

Babylon is a state machine and BSL is its set of operations: "if we consider of Babylon as a state machine, and then BSL is like functions and mappings that go onto the state machine to transform the state machine, I want to make sure that like our cards hit all the BSL"; "All possible states of the board can be reached by these operations. Make it like a real rigorous system." Approved as ("Yes, send it to the build"): the board is the state, every number and every node and edge of the hypergraph; only BSL changes it, so every card, event and tick rule is a composition of BSL operations and nothing changes the board from Rust alone; operations can change topology (add or remove classes, firms, edges), and capital destruction and financial panics (panic spreading along credit edges) are such operations; every operation keeps the world's invariants (value conserved, books balance, deterministic); the operations reach every valid board, and invalid boards stay unreachable. The wiring gate enforces it: every part of the state has a BSL operation that writes it; every card and event compiles to BSL; every BSL operation is used by a card, event or tick rule; tests show each operation keeps the invariants. The build of these checks belongs with the card-system work after the 2027-01-08 work; until then nothing new writes state outside BSL.
