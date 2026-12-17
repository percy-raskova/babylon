# Law register, slice 1: plan

**Date:** 4 December 2026. **Design:** "Government tiers and laws: findings and design"
(Claude Doc, https://claude.ai/artifact/QuiKUQS8GhWy8ekdBSo4Ce). Ruled by the Director on 4 December:
before elections exist, each legislature pursues what the class holding its seats takes (not used by
this slice). Working defaults (coordinator, Director may overrule): the local tier is the economy's
places, with Wayne and Cook as true counties; courts wait.

**Goal.** A read-only projection: the jurisdiction tree (nation, states, places) and the laws each
jurisdiction owns today, mirrored from the financial institutions the opening already captures. Nothing
in the game reads it, so no state, hash, rule or receipt changes. The flag arrives with the first reader
(the god-mode page, slice 1b).

## Task 1: `national_economy::laws`

File: `rust/crates/babylon-persistence/src/national_economy/laws.rs`, `pub mod laws;` in
`national_economy.rs`.

- `Jurisdiction`: `Nation`, `State([u8; 2])` (Census state prefix, DC is 11), `Place(CountyGeoid)`,
  `Outside(EconomicLocation)` (abroad and dependencies, outside the tree). Derives `Ord`.
  `level() -> Option<JurisdictionLevel>` (`Nation`, `State`, `Place`); `parent()`: place to its state,
  state to nation, nation and outside to none.
- `law_register(&FinancialInstitutions, national: PublicAccountId) -> Result<LawRegister, LawRegisterError>`.
  The national account is `Nation` by identity. Any other public account is placed by its
  `InstitutionLocation`: a county is `Place(county)`; foreign or dependency is `Outside`. A public account
  named by a row with no location is `UnlocatedPublicAccount`.
- Rows, each sorted by its fields' order:
  - `TaxRateLaw { jurisdiction, recipient, basis, rate_bps, payers }`: tax rows grouped by
    (jurisdiction, recipient, basis, rate), `payers` counted.
  - `ProgramLaw { jurisdiction, payer, key, rank, terms, recipients }`, sorted by (jurisdiction, payer, key).
  - `BudgetLaw { jurisdiction, account, rule, period_cap, cash_floor }`.
- `LawRegister.jurisdictions`: every jurisdiction a row names plus its ancestors, sorted, no duplicates.

Tests first, in the module: a hand-built `FinancialInstitutions` with accounts at 26163 and 17031, the
national account, one foreign account; the tree, the grouping and counts, the parents, and the refusal.
