+++
date = "2026-12-17"
topics = ["value-theory"]
how = "typed"
said = ["agents make decisions based on money but the actual economic engine of babylon circulates labor hours in the form of {s,v,c}", "Dollars become an imperfect commodity fetish of hours in the most classic sense", "i thought this is why we did all that work abouy TSSP and transformation problen which we discussed in old babylon project"]
where = "Older claude.ai project \"babylon\", chats \"Converting dollars to hours in profit\" and \"MELT summary\"; conversation with Claude, 2026-12-17; ADR038; formerly LEDGER.md 1.1"
+++
# MELT converts labour hours and dollars, and it is settled

Settled. Do not reopen this or ask her about it.

- There is one national MELT (monetary expression of labour time) per tick for each currency zone: τ = money value added ÷ living labour hours. Money ÷ τ gives hours (TVT Axiom B4).
- Living labour hours include unpaid work at home, at a price of zero, and leave out trades that take a share of value (ADR420 R8, R10, K8). The live game has one currency, so it has one MELT for the world.
- Timing follows TSSI: inputs are valued at historical cost, and τ is recomputed every tick. The wage is the money wage v of the New Interpretation.
- The transformation problem is handled by tracking the gap between value and price, not by solving prices of production (THE_FORMALISM D6; ADR038 US3, Σprice = τΣvalue).
- The labour-aristocracy line is wage > τ·γ_basket (about $44 an hour in the July figures).

The first two sentences of hers are from the older project, 6 to 7 April and 17 July 2026; the third is from 17 December 2026.

## Claude's reading

How this sits with wells ruling 1 ("no rate between hours and money, ever", R261121-wells-and-flows, ADR317 R1) is inferred: that is a rule for drawing the wells, which its rulings 3 and 13 keep off the engine, and MELT governs the engine. Ask her only if the two ever conflict in code.

The Python version is at `f754af423^:src/babylon/domain/economics/melt/` (`melt_calculator.py`, `class_position.py`, `rent_differential.py`).
