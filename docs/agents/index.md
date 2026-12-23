# Babylon Wiki Index

Content-oriented catalog of all agent-facing documentation. Updated after every wiki ingest.

## Architecture & Code

- [Architecture Overview](architecture.md) — canonical Rust, persistence, and observer boundary
- [Coding Standards](coding-standards.md) — typed contracts, TDD, commits, and mechanical style
- [Rust Style](rust-style.md) — Google Rust Style Guide conformance and the EXC-01 to EXC-05 register
- [Client Interface](client-interface.md) — layers, rules UI-01 to UI-10, the state tree and the interface gate
- [Wiring Gate](wiring-gate.md) — the commit gate, the floating ratchet in `rust/wiring.toml`, and the agent hooks

## Operations

- [Testing](testing.md) — proportionate native and data-tool validation
- [Commands](commands.md) — mise tasks reference
- [Dependencies and Updates](dependencies.md) — the pin rules, what is fetched, and the weekly and monthly upkeep
- [Gotchas](gotchas.md) — Common pitfalls and debugging lessons

## Governance

- [Governance](governance.md) — Git workflow, session continuity, ai maintenance

## Decisions

- [Decisions ledger](../../ai/decisions/LEDGER.md) — every settled ruling, one line each, and where deleted implementations live in git history. Search it before proposing a design or asking the Director.

## Specifications

- Constitution: `CONSTITUTION.md`
- Data Catalog: `data-catalog.yaml`

## AI State

- Decisions: `ai/decisions/LEDGER.md` (ADR records in `ai/decisions/`)
- Plan and status: Linear project P-PER-1
- State: `ai/state.yaml` (historical evidence only)

## Changelog

- [Wiki Log](log.md) — chronological ingest history
