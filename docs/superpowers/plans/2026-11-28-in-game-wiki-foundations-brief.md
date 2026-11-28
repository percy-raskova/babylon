# In-game wiki foundations: brief for the build agent

Date: 2026-11-28. Branch: `feat/in-game-wiki-foundations` (from `origin/dev` at `56483608e`).
Status: a brief, not a ratified design. `AGENTS.md` and `CONSTITUTION.md` outrank it.

## What the Director asked for

An in-game wiki in the Bevy client. It reads the live game database and shows pages that stay current, like a
real wiki for the game's own world. A page is composed of **cards**. A card is one view on the database.
Wanted page kinds: organizations, businesses, industries, groups, the player's organization, government
agencies, and laws. The wiki is the player's main in-depth way into the database. Language models may add
narrative around the cards later; they never supply a fact.

## What already exists on this branch

Do not build a second system beside these. Extend them.

- **The Archive dossier** (ADR249, ADR253, ADR281, ADR282) is the wiki's first slice. Its code names the wiki
  as the later surface: see the comment at the top of `rust/crates/babylon-client/src/ui/dossier_compose.rs`.
- **Page model**: `ArchiveDossierPage` in `rust/crates/babylon-persistence/src/archive_revision/dossier.rs`
  (title, decision question, signals, Markdown, citations, atoms, links). Page identity is `ArchivePageRef`
  and `ArchiveSubjectKind` in `rust/crates/babylon-persistence/src/archive.rs`. The kinds today are County,
  Organization, Place and Workplace, and the set is closed.
- **Reading**: the client never opens PostgreSQL itself. It uses read capabilities in `babylon-persistence`:
  `SemanticArchiveReader` (`src/reader.rs`, known-only, through the `v_archive_*` views) and
  `ObserverEconomyReader` (`src/observer_reader/`, through the `v_observer_*` views). Reads run on
  `AsyncComputeTaskPool` and are bound to an exact committed period. `ui/dossier_card.rs` shows the pattern.
- **Composition**: `ui/dossier_compose.rs` holds pure functions from page data to chips, signal rows and
  placeholders. New cards follow that style.
- **Screen contract**: every display is declared in `src/decision_surface.rs` and answers a decision
  question. A wiki surface needs its own `SurfaceId`.
- **Interface kit**: native `bevy_ui` on Bevy 0.20, no egui. Use `src/palette.rs`, `ui/pressable.rs` and
  `observer_focus.rs`.
- **Schema**: one current schema, no migration history, in `rust/crates/babylon-persistence/migrations/`
  (`current_schema.sql`, `current_archive.sql`, `current_views.sql`).
- **Earlier design text**: `docs/superpowers/specs/2026-07-27-wiki-content-architecture.md` (draft: Glossary,
  State and Flavor namespaces), `docs/superpowers/specs/2026-07-30-derivation-inspector-design.md` with
  ADR182 (no number is a dead end; structure is public, magnitudes are earned), and
  `docs/superpowers/specs/2026-08-11-organization-game-object-design.md`.

## What the database can and cannot feed today

| Page kind | Live data on this branch | Standing |
| --- | --- | --- |
| Business (company, workplace) | `economic_company_*`, `site_*`, `company_statement_*`, `v_observer_company_*` | Ready to build |
| Organization | `organization_state_*`, `organization_territory_v1`, graph tables | Ready to build |
| Player's organization | `organizer_*` tables, `OrganizerView` | Ready as a view over the organization page |
| County, place | Archive producers exist | Already pages |
| Industry | No table. Client-side grouping in `money_map/industry.rs` | Ruled: twelve trades; waits for ADR313 on `dev` |
| Group (household group, class) | No table on `dev`. The household work is on unmerged branches | Blocked until that work lands |
| Government agency | Nothing | Design first, before laws |
| Law | Nothing | Design after agencies |

`dev` dates from 2026-11-18. The household, country and abroad work of the last ten days is not on it.

## Build order

1. **The card contract.** One typed card is: a subject, a decision question, a typed read against an existing
   reader, a pure composition function, and a citation back to the committed period it read. Write it once,
   with a registry keyed by card kind, so that later cards are additions and never edits to shared code.
2. **The wiki surface.** Declare it in `decision_surface.rs`. Give it a page view that lays out an ordered
   list of cards, links between pages (`subject:` links, with the fog-safe placeholder for an unknown page),
   back and forward, and a way in from the map and from the dossier card.
3. **One page kind end to end: the business page.** It has the richest data. Reach it on screen in the real
   client before any second kind starts.
4. **Bulk work, in parallel, one card per unit.** Each unit adds a card kind for a "ready" row above: company
   identity, owners and claims, sites, balance sheet, income, cash flow, stock on hand, staff roster, hours,
   money in and out, organization state, territory, memberships.
5. **Stop at the rows that wait on a design or a merge.** A new `ArchiveSubjectKind`, a new table or a new producer
   is a new primitive. `AGENTS.md` says to ask the Director first and to record a new ADR.

## Rules that bind every card

- A card shows only what its reader returns. No invented value, no default that looks like data. When a read
  has nothing, the card says what is missing and why.
- In play, pages read through the known-only reader. What the player's organization has not learned stays
  unknown on the page. The full view exists only in observer mode. Player knowledge never enters the tick hash.
- Every value is classified Observed, Derived, Calibrated or Designed, and every number leads somewhere.
- A card that only a test can reach is not done. Name each card's road to the screen, then look at the real
  window (`mise run play`) and compare it with what was intended.
- Narrative from a language model is a separate, later layer over the cards. It is out of scope here.
- Work by `AGENTS.md`: test first, Cargo from `rust/`, gates run one at a time, one build at a time on this
  machine, commit with `mise run commit`, no Sphinx or `cargo doc`.

## Director rulings, 2026-11-28

1. **The wiki extends the Archive.** Wiki pages are Archive pages with more subject kinds and more cards. There
   is one page system. A new page kind needs a producer that publishes its pages each period, and an ADR.
2. **Industries are a page kind, grouped by the twelve trades of ADR313.** That work is not on `dev` yet. Until
   it merges, a business card carries its trade as a label only. Do not promote the money map's grouping.
3. **Agencies are designed before laws.** A law then attaches to the agency that enforces it. Neither is built
   in this pass; the design comes first.
4. **Known-only in play, full view in observer mode.** In play, every page shows only what the player's
   organization knows. The observer and debug mode also offers the full view, for the Director and for testing.
   The two never mix on one page, and the page says which view it is showing.
