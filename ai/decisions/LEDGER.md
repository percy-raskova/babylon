# Decisions ledger

<!-- vale off -->

This file lists every settled design ruling, one line each, with its source and
date. Before you propose a design, or ask the Director a question, search this
file for the topic (`rg -i '<topic>' ai/decisions/LEDGER.md`), then read the
record it points to, then check git history for an earlier implementation
(section 4). Bring the Director only what this file and history leave open. If
two lines here disagree, the later one governs unless a line says otherwise;
say which two you found.

Keep it current: add a line in the same PR that records a new ruling. A ruling
with an ADR needs no hand-written line; section 5 is generated from
`ai/decisions/index.yaml` by `mise run decisions:ledger`, and
`mise run check:decisions-ledger` fails in CI when it is stale.

## 1. Rulings recorded outside an ADR

Newest first. "Director" is the project owner. Quotes are the Director's words.

| Date | Ruling | Source |
| --- | --- | --- |
| 2026-12-17 | Wiring is enforced by machine: a commit or PR that leaves a subsystem unwired, or adds a floating one without a Linear issue and a target, is refused ("definitively send red alerts, refuse a commit, make sure everything is wired"). | Director, conversation with Claude; built as the wiring gate, `docs/agents/wiring-gate.md` |
| 2026-12-17 | Agents check this ledger and git history before proposing a design or asking the Director, and port settled work instead of re-deriving it ("we already did this work. We don't need to repeat this"). | Director, conversation with Claude |
| 2026-12-17 | Class orientation: a class orients by whether it "rates its probability of survival with a revolutionary movement as being higher than the probability of survival of acquiescence to fascism". The player's job is to change those odds so classes align with the organization. | Director, conversation with Claude; research in the Class orientation report (Claude Doc), builds on the Life Raft ruling below |
| 2026-12-17 | Imperial-rent cascade: "the first world can have a revolution due to a combination of losing access to peripheral labor + an organized domestic resistance. they create the conditions as a cascading effect." So `imperial-rent.bsl` and `fundamental-theorem.bsl` are wired in as a conditional, not as "core revolution impossible". The peripheral side is an exogenous rent input for now. | Director, conversation with Claude |
| 2026-12-17 | BSL owns the theory rules. Moddability is part of the game, so the theory is wired through BSL, as foundation alongside the playable loop. | Director, conversation with Claude |
| 2026-12-17 | Wire what exists before building new systems; nothing may float outside the live game. | Director, conversation with Claude |
| 2026-12-17 | 2027-01-08 is a soft checkpoint, not a deadline: release something complete rather than something rushed. Scope kept for it: a winnable strike, BSL and the theory rules wired, flow arrows on the hypergraph, an elections preview in god mode if elections are not ready. Other tendencies wait until the core is settled. | Director, conversation with Claude; Linear PER-416 |
| 2026-12-17 | The City PD decision model merges without on/off flags. | Director, conversation with Claude; PR #1237 |
| 2026-12-17 | The next mechanic after elections and the January work is the military / urban guerrilla option. | Director, conversation with Claude |
| 2026-12-03 | A v1 game runs 260 periods (20 years) from founding, then ends and returns the world state. The Party clock in `docs/gameplay/2026-10-25-porch-02.md` §6 stays the long-term plan. | Director; formerly in AGENTS.md |
| 2026-12-03 | Development runs in god mode; add player-knowledge filters one at a time later. | Director; formerly in AGENTS.md |
| 2026-12-03 | The hex is where an action happens, not what the player aims at; an action aims at a typed target (Amendment U in ADR091, ADR317). | Director; formerly in AGENTS.md |
| 2026-12-03 | Non-player actors act through the same act schema as the player; "Event" names that schema (ADR340, PR #1102). | Director; formerly in AGENTS.md |
| 2026-12-03 | The 3x3 of ADR177 and ADR187 is the player-facing grammar. The demo makes six work: investigate, agitate, organize, strike, mutual aid, and capital strike played by the business, plus state repression. Blockade, occupation and damage wait. | Director; formerly in AGENTS.md |
| 2026-12-03 | Linear P-PER-1 tracks v1 in four milestones: 1 the country holds (ADR343's six criteria over 52 periods, PER-370; then BSL phases, PER-377, ADR339); 2 interface stage 3 (PER-372); 3 the pay fight (PER-371, PER-375, PER-376); 4 a Wayne organizer campaign (PER-366, PER-369). | Director; ADR341, ADR343 |
| 2026-11-21 | Wells and flows, rulings 1 to 21: among them, hours and money are two streams with "no rate between them, ever" (1); the wells are a display reading and the engine is not touched (3); four corners, revolutionary and national liberation at the top, liberal and fascist at the base (19). | `docs/superpowers/specs/2026-11-21-field-and-particles-design.md` §2.1; ADR317 |
| 2026-10-25 | Life Raft: the opportunist and militia routes are "true-by-default, not set in stone". Households move to the revolutionary side only for a proven material alternative (food, housing, clinics, defence, and survival against a State operation), not "a fiery speech". P(S\|A) takes the better of the reformist buffer and the militia payout. | `docs/gameplay/research/20-reactionary-subject-fascist-militias-and-life-raft-bifurcation.md` §1 item 3 and L681–903 |
| 2026-08-14 | Ideology is "a gravitational pull that commands labor viz a viz hegemony" (W12); organized mass work moves minds and communications alone move nothing (W5); organizations carry lines, populations carry shares (W6); the old [-1,1] ideology scalar is struck (W11). | ADR204 |
| 2026-08-14 | The Consciousness Coupling Law draft is superseded by non-adoption; its rule that verbs touch the ledger and edges, never the worldview directly, is kept. | Worldview spec of 2026-08-14; draft at `ai/_inbox/amendment-consciousness-coupling-law.md` |
| 2026-06-29 | f to r (fascist to revolutionary) is not a class dynamic; r to f and r to l (sellout, informants) are. A household at f moves to r only through the f to r gate in §1.2: it is losing its stake, it is next to a revolutionary pole, and it has a solidarity edge. | Older claude.ai project "babylon", chat "Ideology as Shannon entropy and value production"; spec-071 §9.4 |

### 1.1 Settled: MELT, converting labour hours and dollars

Settled. Do not reopen this or ask the Director about it.

- There is one national MELT (monetary expression of labour time) per tick
  for each currency zone: τ = money value added ÷ living labour hours. Money
  ÷ τ gives hours (TVT Axiom B4).
- Timing follows TSSI: inputs are valued at historical cost, and τ is
  recomputed every tick. The wage is the money wage v of the New
  Interpretation.
- The transformation problem is handled by tracking the gap between value
  and price, not by solving prices of production (THE_FORMALISM D6; ADR038
  US3, Σprice = τΣvalue).
- The labour-aristocracy line is wage > τ·γ_basket (about $44 an hour in the
  July figures).
- In the Director's words: "agents make decisions based on money but the
  actual economic engine of babylon circulates labor hours in the form of
  {s,v,c}", and "Dollars become an imperfect commodity fetish of hours in the
  most classic sense". On 2026-12-17 the Director added: "i thought this is
  why we did all that work abouy TSSP and transformation problen which we
  discussed in old babylon project".
- Sources: older claude.ai project "babylon", chats "Converting dollars to
  hours in profit" (2026-04-06/07) and "MELT summary" (2026-07-17);
  `ai/_inbox/archive/wage-value-contradiction.md`; `ai/THE_FORMALISM.md` D6;
  ADR038.
- How this sits with wells ruling 1 ("no rate between hours and money,
  ever", ADR317 R1) is inferred, not ruled: R1 is a rule for drawing the
  wells, which rulings 3 and 13 keep off the engine, and MELT governs the
  engine. Confirm with the Director only if the two ever conflict in code.
- Code: the Python version is at `f754af423^:src/babylon/domain/economics/melt/`
  (`melt_calculator.py`, `class_position.py`, `rent_differential.py`). Rust
  has no MELT code yet; port that one.

### 1.2 Settled: how classes orient

Confirmed on 2026-12-17 by the research task against the records named.
These refine the class-orientation ruling in the table above.

| Ruling | Source |
| --- | --- |
| Acquiescence is one offer, liberal while imperial rent is secure and fascist once it is threatened. Liberalism and fascism are not two separate options for a class. | Director's comment on the Class orientation report, 2026-12-17: "read george Jackson blood on my eye bc liberalism is a kind of fascism also see mim"; `reports/director-essay-fascism-digest-2026-08-17.md` |
| Agitation is a baseline every population carries; organization gives it direction. | Director's comment on the Class orientation report, 2026-12-17: "people naturally have a baseline of agitation, organization and a movemeny are what channels it and gives it shaoe"; ADR016 |
| A delivered social wage lowers the subsistence bar a household must clear. Reform redistributes value; it never creates it. | ADR135 (P25 U9); `f754af423^:src/babylon/engine/systems/survival.py` |
| The f to r gate: a household moves from fascist to revolutionary only when it is losing its stake, is next to a revolutionary pole, and has a solidarity edge. Otherwise the flow is zero. | spec-071 §9.4; `apply_fr_gate` in `f754af423^:src/babylon/formulas/consciousness_routing.py`, added in `9612eab18` |
| When imperial rent falls, agitation is routed to the three poles by material position, not created fresh. | ADR016, ADR082; `route_agitation_to_ternary` and `compute_agitation_delta` in the same file |

Older code worth reading before porting: `src/babylon/formulas/survival_calculus.py`
(its sigmoid does not carry over under Amendments AM and AN),
`src/babylon/domain/bifurcation/` and
`src/babylon/domain/economics/crisis/bifurcation.py`, all at `f754af423^`.

## 2. The Constitution

`CONSTITUTION.md` v4.6.0 is the law. ADR221 (Amendment AH) maps every earlier
version and amendment into v4 without rewriting history. The amendments in
force under v4:

| Amendment | Ruling | Record |
| --- | --- | --- |
| AH | Game-first refoundation: emergent entertainment and expressive agency first. | ADR221 |
| AJ | Exact finite material transition kernels; a pinned decision model may supply one actor's odds between periods. | ADR248 |
| AK | One four-week period is the simulation tick. | ADR257 |
| AM | No imposed functional form, sigmoid included; response shapes emerge. | ADR300 |
| AN | Storms may draw inside a period, and a single actor rolls among its open acts. | ADR329, ADR328 |
| AO | A Designed number may stand in for an emergent shape only if it passes the play test, named and stated. | ADR345 |

## 3. Where the rulings are applied in code

`rust/wiring.toml` lists every subsystem and whether the game reaches it.
`mise run wiring:report` prints it by status. A ruling with no live row is
settled but not built: build it, don't re-decide it.

## 4. Deleted implementations in git history

Read old code with `git show <commit>^:<path>` (the state just before the
deleting commit) or `git show <tag>:<path>`. Port or adapt it rather than
re-deriving it, and cite the commit.

| Commit or tag | Date | What it removed, and where to look |
| --- | --- | --- |
| `f754af423` | 2026-09-06 | The Python engine (2,029 files). Survival calculus: `src/babylon/formulas/survival_calculus.py`, `src/babylon/engine/systems/survival.py`, `src/babylon/config/defines/survival.py`. Consciousness and ideology: `src/babylon/formulas/consciousness.py`, `consciousness_routing.py`, `src/babylon/engine/systems/ideology.py`, `src/babylon/models/entities/consciousness.py`. George Jackson bifurcation: `src/babylon/domain/bifurcation/`, `src/babylon/engine/bifurcation_monitor.py`. MELT: `src/babylon/domain/economics/melt/`. Imperial rent: `src/babylon/domain/economics/tick/system/imperial_rent.py`, `src/babylon/engine/scenarios/imperial_circuit.py`. Sentinels (ADR068, ADR109): `src/babylon/sentinels/`. |
| `p27-python-freeze` | 2026-07-30 | Tag before the Rust refoundation; BSL citations read it. Older than `f754af423^`, so prefer that for the last Python state. |
| `1dba8d6d5` | 2026-08-31 | The Python headless runner (`src/babylon/engine/headless_runner/`), at the one-way Rust authority cutover. |
| `e83dff508` | 2026-08-26 | The Django web stack. |
| `7d9f0d942`, `521aa80fe` | 2026-08-10 | The Ratatui client and the Python client periphery (Amendment AF, ADR186). |
| `40cdb62d1`, `2c7cc1591` | 2026-07-21, 2026-07-10 | `src/frontend` and the legacy web frontend. |
| `08e3c6380` | 2026-07-24 | The frontend-anchored sentinel sensors. |
| `archive/v0.3.7.1-george-jackson-validated` | 2025-12-11 | The first George Jackson bifurcation model with its empirical validation (ADR016). |
| `archive/v0.2.3-rent-trinity` | 2026-01-30 | The Rent Trinity economics sprint. |
| `archive/053-conservation-invariants` | 2026-05-06 | Conservation-invariant property tests. |
| this ledger's PR | 2026-12-17 | `docs/agents/adrs/ADR-001` to `ADR-006` (a Python refactoring sequence, numbered apart from `ai/decisions`), the deleted web client's frontend prompts in `docs/agents/`, and the retired `.serena`, `.opencode`, `.specify`, `openwiki` and `.claude/agents/math-debugger.md` agent files. |

## 5. Every ADR

Generated; do not edit by hand. Status is the record's own. A later ADR in the
last column supersedes some or all of it: read that ADR's `supersedes` field to
see how much.

<!-- BEGIN GENERATED ADR TABLE: tools/decisions_ledger.py -->

| ADR | Date | Status | Ruling | Later ADRs that supersede it in whole or part |
| --- | --- | --- | --- | --- |
| [ADR364](ADR364_seats_laws_and_the_county_election.yaml) | 2026-12-16 | proposed | A seat is held by an organization and a body pursues what the class holding its majority takes; a county election is counted household by household from what each known slate would leave in a household's own books; a law is a row won by a… |  |
| [ADR363](ADR363_the_organization_grows_before_a_call.yaml) | 2026-12-15 | accepted | The organization grows before a call; an organizing demand counts as what joining brings, members give contact hours at their own workplace, and the helpers of an owner-run business may strike while its owner cannot be struck |  |
| [ADR362](ADR362_a_short_county_chooses_creditors_or_city_pd.yaml) | 2026-12-14 | accepted | A county that cannot pay its rows borrows the idle cash of its own businesses; when it can borrow no more it chooses whether its creditors or City PD's force are paid first, and each payment it skips raises the rate it pays |  |
| [ADR361](ADR361_oppositions_read_from_measured_sides.yaml) | 2026-12-14 | proposed | The game's contradictions are oppositions read each period from two measured sides, and the principal one is ranked by a declared rule |  |
| [ADR360](ADR360_organize_at_a_county_workplace.yaml) | 2026-12-13 | proposed | The organizer may organize at any waged workplace of its county; its contact there invites slices of the workplace's household groups, so the organization can grow members where a call could win |  |
| [ADR352](ADR352_in_game_wiki_card_contract.yaml) | 2026-11-28 | accepted | The in-game wiki extends Archive pages with typed composed cards |  |
| [ADR351](ADR351_campaign_workspace_in_database.yaml) | 2026-11-29 | accepted | Save the player's campaign workspace in the database |  |
| [ADR350](ADR350_client_interface_architecture.yaml) | 2026-11-29 | accepted | The Bevy client follows one interface architecture with a state tree, theme, kit and gate |  |
| [ADR349](ADR349_a_call_where_the_organization_has_members.yaml) | 2026-12-13 | proposed | The organization may call a stoppage at any workplace where it has members, and before it calls it sees a forecast of what a stoppage there costs the employer against what it costs the strikers |  |
| [ADR348](ADR348_an_invitation_reaches_a_slice_of_a_pool.yaml) | 2026-12-12 | proposed | An invitation reaches a few households of a workplace's household group; they join as a member share of the group, pay dues and are paid strike pay at that scale |  |
| [ADR347](ADR347_state_and_federal_forces_escalate.yaml) | 2026-12-12 | accepted | A state force and a federal force join City PD through State tree nodes 5 and 6, and god mode shows tier pages from county to nation |  |
| [ADR346](ADR346_observer_history_checkpoints.yaml) | 2026-12-12 | accepted | Each committed period stores the observer's folded order history, bound into its envelope, so a cold read starts from it |  |
| [ADR345](ADR345_amendment_ao_designed_numbers_for_play.yaml) | 2026-12-10 | accepted | Amendment AO admits Designed numbers that pass the play test where Amendment AM would otherwise require an emergent response |  |
| [ADR344](ADR344_city_pd_detains_known_organizers.yaml) | 2026-12-09 | accepted | City PD may detain the best-documented participant of a known organization, and the State's tree advances by budget and documented threat |  |
| [ADR343](ADR343_the_economy_is_good_enough_for_a_game.yaml) | 2026-12-05 | accepted | The economy is good enough for a game when six criteria pass over 52 periods; then the Wayne organizer campaign becomes the main line |  |
| [ADR342](ADR342_class_as_a_hypergraph.yaml) | 2026-12-04 | proposed | Class is a hypergraph of relations to revenue, read each period from the households' own relations |  |
| [ADR341](ADR341_a_playable_country_for_v1.yaml) | 2026-12-03 | accepted | What "playable" means for v1, as a testable finish line, and milestone 4 cut into buildable pieces |  |
| [ADR340](ADR340_events_are_the_schema_agenda_items_god_mode_pages.yaml) | 2026-12-03 | accepted | Every record is an event and acts are events; the design's events are agenda items; god mode shows everything on a page |  |
| [ADR339](ADR339_material_circuit_as_composable_phases.yaml) | 2026-12-03 | proposed | BSL presents the material circuit as a composite of typed phases over conserved places |  |
| [ADR338](ADR338_the_big_pull_request_is_cut_and_merged.yaml) | 2026-11-29 | accepted | Pull request 1074 is cut after the country's count and merged to dev; the work goes on in smaller pull requests |  |
| [ADR337](ADR337_a_fund_is_raised_among_the_people.yaml) | 2026-11-29 | accepted | What moves a household to give when an organization asks the people for money; a fund is raised, and how is not yet worked out |  |
| [ADR336](ADR336_host_policy_v15.yaml) | 2026-11-29 | accepted | Babylon gets a second Cargo build lane on the fast disk |  |
| [ADR335](ADR335_the_pay_fight_and_the_country_take_turns.yaml) | 2026-11-29 | accepted | The pay fight's first part and the country take turns; the rebuilt country's first eight periods counted, and what the count mended |  |
| [ADR334](ADR334_the_world_outside_design_approved_holders_franchise_cast.yaml) | 2026-11-28 | accepted | The world outside design approved; who holds each of twenty-three states and the European Union; Israel the franchise; same hours and a lower wage; movements by place and kind with names the narrator may invent; core and periphery read fro… |  |
| [ADR333](ADR333_the_world_outside_becomes_traders_and_agents.yaml) | 2026-11-28 | accepted | The regions abroad stop being simulated and become traders that roll; only named states and the European Union take dice; movements abroad are organizations; a state pursues what the class holding it takes |  |
| [ADR332](ADR332_county_review_contact_room_hours_and_roster_confirmed.yaml) | 2026-11-28 | accepted | The County Review's three open questions answered; the review contact sits under mobilize, the room's hours belong to the period just closed, the roster's exact table is lawful |  |
| [ADR331](ADR331_public_agencies_approved_duties_dice_free_services_am_accepted.yaml) | 2026-11-28 | accepted | The public agencies design approved; duties are law, a pooled body rolls, free services count as support; the City PD rolls a period later; Amendment AM's wording accepted |  |
| [ADR330](ADR330_three_trades_paced_public_bodies_know_bid_reopen_show.yaml) | 2026-11-28 | accepted | The three country trades are paced until the numbers close; a public body never outbids, shows its rule, budget and acts, reads the state's records, and reopens by its funding rule or a private buy-out |  |
| [ADR329](ADR329_amendment_an_storms_and_dice.yaml) | 2026-11-28 | accepted | Amendment AN lets a storm draw inside a period and a single actor roll among its open acts, with odds from a recorded decision model |  |
| [ADR328](ADR328_dice_for_actors_shared_custom_approved_agencies_framed.yaml) | 2026-11-27 | accepted | A decision model sets the odds for single actors and the seed rolls; Amendment AM stands; a need's purse is shared among its sellers; the shared custom design approved; public bodies pursue what their funding rules pay, at three levels |  |
| [ADR327](ADR327_shared_custom_now_own_pace_agencies_as_agents.yaml) | 2026-11-27 | accepted | The first months played; shared custom now; every private job busy at its own pace; public agencies as agents; the events design approved |  |
| [ADR326](ADR326_seven_choices_of_the_countrys_numbers.yaml) | 2026-11-26 | accepted | Seven choices of the country's numbers, ruled; the benefit at each place's own cost; every place opens even |  |
| [ADR325](ADR325_the_countrys_numbers_before_the_pay_fight.yaml) | 2026-11-25 | accepted | The country's numbers before the pay fight; three bands now; public provision outside two sellers' rules | ADR335 |
| [ADR324](ADR324_the_country_before_more_of_the_small_world.yaml) | 2026-11-24 | accepted | The country before more of the small world; a country bench, then the country's opening; the pay fight after | ADR335 |
| [ADR323](ADR323_the_pay_fight.yaml) | 2026-11-24 | accepted | The pay fight; real wins, the payer shown; measures only nudge; a call commands nobody; a win is a contract |  |
| [ADR322](ADR322_whose_hours.yaml) | 2026-11-23 | accepted | Hours back by claim; the bribe against the clock; lending, rent, guarding store nothing; stored hours next |  |
| [ADR321](ADR321_the_six_rules_as_measured.yaml) | 2026-11-23 | accepted | The six rules are built as measured; the test is scored where there is a fund; a rule turns on at any period |  |
| [ADR320](ADR320_screen_first_the_small_world_in_the_client.yaml) | 2026-11-23 | accepted | Screen first; the small test economy runs in the client, drawn by its ties, with labelled shocks |  |
| [ADR319](ADR319_a_shock_is_not_a_failure.yaml) | 2026-11-22 | accepted | The test economy is judged by play; slumps end, scars stay, and a swing is not a failure |  |
| [ADR318](ADR318_who_carries_a_losing_workplace.yaml) | 2026-11-22 | accepted | An owner covers a loss only while it is their best use; a bank carries a workplace by its capital, for a term |  |
| [ADR317](ADR317_field_and_particles.yaml) | 2026-11-21 | accepted | The economy is drawn as a field of household groups, with hours and money as two streams and no rate | ADR334 |
| [ADR316](ADR316_attributed_membership_is_served.yaml) | 2026-11-22 | accepted | A node's membership of a hyperedge carries declared, typed values, and BSL reads and writes them |  |
| [ADR315](ADR315_homes_rent_and_nation.yaml) | 2026-11-21 | accepted | Rent has an author, a home is lost by the law's own steps, home values move, and nations are hyperedges |  |
| [ADR314](ADR314_how_the_economy_adjusts.yaml) | 2026-11-21 | accepted | The economy adjusts by prices, plans, credit, pay and capital that move, and comes back from a slump changed | ADR334 |
| [ADR313](ADR313_the_national_economy_opens_in_balance.yaml) | 2026-11-20 | accepted | The national economy opens in balance, with twelve trades, observed pay, tiers and benefits | ADR334 |
| [ADR312](ADR312_the_price_of_a_short_market.yaml) | 2026-11-20 | accepted | In a short market the price paid rises until what buyers can pay for equals what there is |  |
| [ADR311](ADR311_host_policy_v14.yaml) | 2026-11-19 | accepted | Babylon's Rust build budget rises to eight CPUs and eight Cargo jobs |  |
| [ADR306](ADR306_household_units_in_wayne.yaml) | 2026-11-20 | accepted | Give each Wayne household unit its own account, cut once from its budget group at the opening |  |
| [ADR305](ADR305_rule_of_thirds_anchoring_law.yaml) | 2026-11-19 | accepted | Adopt the rule of thirds as the anchoring law for household wealth and for who works |  |
| [ADR304](ADR304_city_pd_payroll.yaml) | 2026-11-19 | accepted | Name the City PD's payroll in the county's books and separate its three numbers |  |
| [ADR303](ADR303_county_review_dispositions.yaml) | 2026-11-19 | accepted | Fix what the County Review shows of class and nation, and the dispositions of the aid roll and graph payload |  |
| [ADR302](ADR302_household_roster_and_counting.yaml) | 2026-11-19 | accepted | Count Wayne households into positions by workplace, with declared exact splits |  |
| [ADR301](ADR301_county_review_session.yaml) | 2026-11-19 | accepted | Hold a recurring County Review session in which Wayne households act on their own money |  |
| [ADR300](ADR300_amendment_am_no_imposed_functional_form.yaml) | 2026-11-19 | accepted | Amendment AM writes the no-imposed-functional-form ruling into the Constitution |  |
| [ADR299](ADR299_wayne_relief_hearing.yaml) | 2026-11-18 | accepted | Give household groups distinct mandates at the Wayne relief hearing |  |
| [ADR298](ADR298_national_household_lifecycle.yaml) | 2026-11-15 | accepted | Connect national household reproduction to demographic stocks and the next economic period |  |
| [ADR297](ADR297_national_company_accounts_and_investment.yaml) | 2026-11-14 | proposed | Capture national company ownership, treasury and investment choices |  |
| [ADR296](ADR296_national_game_grain.yaml) | 2026-11-10 | accepted | Generate a Designed national economy before live economic expansion |  |
| [ADR295](ADR295_native_readiness_proof_fence.yaml) | 2026-11-10 | accepted | Native readiness precedes a private authenticated period proof fence |  |
| [ADR294](ADR294_native_timing_and_memory_qualification.yaml) | 2026-11-09 | accepted | Native qualification requires ordinary timing and independently captured memory |  |
| [ADR293](ADR293_wayne_resource_allocations.yaml) | 2026-11-06 | accepted | Authenticated Wayne allocations preserve requests, material legs and one response |  |
| [ADR292](ADR292_bounded_cargo_intermediates.yaml) | 2026-11-05 | accepted | Babylon leases a single Cargo intermediate directory on the media mount |  |
| [ADR291](ADR291_first_state_opponent_observation.yaml) | 2026-10-29 | accepted | A City PD unit observes known public organizing through finite, receipted means | ADR331 |
| [ADR290](ADR290_host_policy_v12.yaml) | 2026-10-28 | accepted | Babylon deploys host policy v12 for its current Rust bootstrap |  |
| [ADR289](ADR289_retain_postgresql_campaign_owner_and_retire_sqlite_experiment.yaml) | 2026-10-27 | accepted | Retain PostgreSQL as the sole campaign owner; retire the SQLite store experiment |  |
| [ADR288](ADR288_postgres_capability_comparison_and_sqlite_service_cost.yaml) | 2026-10-27 | superseded | PostgreSQL native capabilities vs SQLite-plus-services, ranked, with the hand-built disclosure cost named |  |
| [ADR287](ADR287_embedded_sqlite_campaign_owner_and_compact_state.yaml) | 2026-10-24 | superseded | One embedded SQLite 3.53.1 campaign owner replaces PostgreSQL persistence |  |
| [ADR286](ADR286_google_rust_style_conformance.yaml) | 2026-10-23 | accepted | Babylon Rust code follows the Google Rust Style Guide under a bounded exception register |  |
| [ADR285](ADR285_work_conserving_outbound_residuals.yaml) | 2026-10-06 | accepted | Outbound allocation uses feasible residual resources within each existing pass |  |
| [ADR284](ADR284_exact_archive_provenance.yaml) | 2026-10-06 | accepted | Exact Archive citations share immutable campaign provenance |  |
| [ADR283](ADR283_exact_graph_membership_vectors.yaml) | 2026-10-06 | accepted | Exact graph membership vectors share immutable campaign storage |  |
| [ADR282](ADR282_authenticated_archive_page_bodies.yaml) | 2026-10-04 | accepted | Archive page bodies retain exact semantics in a bounded compressed tuple |  |
| [ADR281](ADR281_authenticated_archive_membership_checkpoints.yaml) | 2026-10-04 | accepted | Frozen Archive membership uses authenticated checkpoint bases |  |
| [ADR280](ADR280_development_budgets_prioritize_play.yaml) | 2026-10-03 | accepted | Development budgets prioritize the playable national economy |  |
| [ADR279](ADR279_exact_territory_definitions.yaml) | 2026-10-03 | accepted | Exact territory definitions serve current and historical reads |  |
| [ADR278](ADR278_measured_save_footprint.yaml) | 2026-10-03 | accepted | Save footprint determines history storage |  |
| [ADR277](ADR277_active_economy_and_sealed_accounting_history.yaml) | 2026-10-03 | accepted | Living economy and sealed history have separate storage roles |  |
| [ADR276](ADR276_generated_identity_lookup_descriptors.yaml) | 2026-10-03 | accepted | Generated identity descriptors preserve each period's exact typed lookup |  |
| [ADR275](ADR275_material_gifts_and_delayed_practice.yaml) | 2026-10-03 | accepted | Material gifts retain separate owners and delayed practice authority |  |
| [ADR274](ADR274_period_local_material_lookup_ownership.yaml) | 2026-10-03 | accepted | Period material lookups retain the opening seed and current identities |  |
| [ADR273](ADR273_interim_save_budget_and_rotating_qualification.yaml) | 2026-10-02 | accepted | Interim save budget and one rotating national qualification campaign |  |
| [ADR272](ADR272_compact_material_storage_and_typed_lookups.yaml) | 2026-10-02 | accepted | Shared typed lookups and lossless columns store exact history |  |
| [ADR271](ADR271_national_storage_budget_and_marker_validation.yaml) | 2026-10-02 | accepted | A bounded national save validates event continuity once at its commit marker |  |
| [ADR270](ADR270_household_time_and_material_organizer.yaml) | 2026-10-02 | accepted | Household time and material support constrain independently authorized organizational practice |  |
| [ADR269](ADR269_sparse_household_budgets.yaml) | 2026-10-02 | accepted | Sparse counted household budgets preserve separate earnings and ownership exposure |  |
| [ADR268](ADR268_productive_equipment_and_installation.yaml) | 2026-10-01 | accepted | Real equipment, installation work and wear supply process capacity |  |
| [ADR267](ADR267_resident_workplace_staffing.yaml) | 2026-10-01 | accepted | Resident members under one graph-owned workplace staffing decision | ADR269 |
| [ADR266](ADR266_funded_public_and_ownership_flows.yaml) | 2026-10-01 | accepted | Captured ownership and public policies post funded flows through the common monetary close | ADR268 |
| [ADR265](ADR265_captured_economic_catalog.yaml) | 2026-10-01 | accepted | One captured economic catalog initializes the shared runtime with explicit geography | ADR269 |
| [ADR264](ADR264_period_service_provision.yaml) | 2026-09-20 | accepted | Native period services precede goods production in the shared material close | ADR266, ADR268 |
| [ADR263](ADR263_recurring_national_economy.yaml) | 2026-09-20 | accepted | Recurring national and foreign economies share one material and monetary circuit | ADR264, ADR266, ADR268 |
| [ADR262](ADR262_native_organizer_practice.yaml) | 2026-09-13 | accepted | Native organizer practices consume committed time and produce earned reports and cooperation evidence | ADR270 |
| [ADR261](ADR261_authored_material_cycle.yaml) | 2026-09-12 | accepted | BSL explicitly invokes the existing Michigan material cycle |  |
| [ADR260](ADR260_statewide_commodity_circulation.yaml) | 2026-09-09 | accepted | Finite statewide commodities use captured physical paths and merchant accounts | ADR263, ADR265, ADR285 |
| [ADR259](ADR259_shared_freight_capacity.yaml) | 2026-09-08 | accepted | Michigan supply chains share one Designed freight-capacity account | ADR260 |
| [ADR258](ADR258_authored_campaign_parameters.yaml) | 2026-09-06 | accepted | Typed authored parameters belong to each committed campaign | ADR259 |
| [ADR257](ADR257_four_week_simulation_interval.yaml) | 2026-09-06 | accepted | Amendment AK makes one four-week period the simulation tick | ADR258 |
| [ADR256](ADR256_same_window_campaign_lifecycle.yaml) | 2026-09-06 | proposed | One window and runtime-owned campaign switching |  |
| [ADR255](ADR255_graph_owned_staffing_composition.yaml) | 2026-09-06 | accepted | Graph-owned staffing in the detached material close | ADR257, ADR258, ADR261 |
| [ADR254](ADR254_archive_notification_wakeups.yaml) | 2026-09-05 | accepted | PostgreSQL wakeups for the owned Archive worker | ADR256 |
| [ADR253](ADR253_immutable_archive_revisions_and_adoption.yaml) | 2026-09-05 | proposed | Immutable Archive revisions and exact historical observations | ADR256 |
| [ADR252](ADR252_native_development_toolchain.yaml) | 2026-09-04 | accepted | Native development and release tooling without Nix |  |
| [ADR251](ADR251_durable_g4_observer_and_material_activation.yaml) | 2026-09-04 | accepted | One durable Michigan observer game, explicit material-circuit activation, and a native three-dimensional presentation | ADR253, ADR257 |
| [ADR250](ADR250_economy_first_gate_order.yaml) | 2026-09-04 | accepted | Director gate-sequence ruling 2026-09-04: economy circuit built and UI-validated before any pandemic benchmark; COVID E0 deleted, COVID merged after player agency (G3, G4 circuit, G5 agency, G6 COVID, G7 2008, G8 representative world); thi… | ADR251 |
| [ADR249](ADR249_semantic_atom_content_architecture.yaml) | 2026-09-03 | accepted | PER-23 Director design rulings 2026-09-03: semantic atoms (content-addressed, append-only, grant-keyed) as the atomic content unit with tables-for-invariants/views-for-compositions; Babylon Markdown = GFM 0.29 + subject: scheme links (bare… | ADR253 |
| [ADR248](ADR248_finite_material_transition_kernels.yaml) | 2026-09-01 | accepted | Amendment AJ adds exact finite material transition kernels, deterministic event pushforwards, and transactional choice evidence as a closed BSL law | ADR329 |
| [ADR247](ADR247_dependabot_exact_head_only_automation.yaml) | 2026-08-31 | accepted | Dependabot automation removes the unwritable actor-triggered label phase and retains one exact-head workflow-run authority |  |
| [ADR246](ADR246_codex_rust_host_boundary.yaml) | 2026-08-28 | accepted | Babylon adopts NNS-104 policy v11 as one byte-identical Codex Rust host boundary with repository-local build state and repository-specific budgets |  |
| [ADR245](ADR245_dependabot_bounded_retry_and_label_transport.yaml) | 2026-08-30 | accepted | Dependabot automation uses typed merge outcomes, bounded exact-head evidence retries, and Issues REST label transport |  |
| [ADR244](ADR244_committed_tick_postgresql_storage_v1.yaml) | 2026-08-27 | accepted | Migration 0004 stores every CommittedTickEnvelopeV1 family in one exact schema-qualified PostgreSQL relation without activating Rust writes |  |
| [ADR243](ADR243_committed_tick_envelope_v1.yaml) | 2026-08-27 | accepted | CommittedTickEnvelopeV1 binds every mandatory tick output to exact whole-payload retry equality before PostgreSQL activation |  |
| [ADR242](ADR242_tick_commit_claim_v1.yaml) | 2026-08-27 | accepted | TickCommitClaimV1 binds a durable campaign and tick directly to the kernel-owned content identity before PostgreSQL activation |  |
| [ADR241](ADR241_copilot_advisory_merge_policy.yaml) | 2026-08-26 | accepted | Copilot evidence is advisory while exact-head CI and unresolved review threads remain hard merge boundaries |  |
| [ADR240](ADR240_replay_action_tick_content_identity.yaml) | 2026-08-26 | accepted | TickContentHashV1 owns canonical replay-tick identity while campaign durability and P27 evidence stay separate | ADR329 |
| [ADR239](ADR239_routed_material_circuit_v2.yaml) | 2026-08-26 | accepted | Routed Material Circuit V2 reserves exact corridor capacity and advances one authoritative freight-lot state before delivery and realization | ADR257 |
| [ADR238](ADR238_material_circuit_v1.yaml) | 2026-08-26 | accepted | Material Circuit V1 makes orders, exact stocks, delayed delivery, realization, and Leontief production one conserved Rust transition | ADR257 |
| [ADR237](ADR237_strike_proposal_v2.yaml) | 2026-08-26 | accepted | Strike Proposal V2 requires authoritative habitation and material worker connection while leaving every affected cohort independent |  |
| [ADR236](ADR236_practice_resource_allocation_v2.yaml) | 2026-08-26 | accepted | Practice Resource Allocation V2 derives exact material requests from sealed content and conserves scarcity without order priority |  |
| [ADR235](ADR235_resolved_practice_batch_v2.yaml) | 2026-08-26 | accepted | ResolvedPracticeBatchV2 binds exact accepted proposals to committed authority without allocation priority or a self-referential digest | ADR240 |
| [ADR234](ADR234_practice_intent_v2.yaml) | 2026-08-26 | accepted | PracticeIntentV2 binds stable proposals to authoritative habitation while preserving V1 and granting no material eligibility |  |
| [ADR233](ADR233_practice_input_authority_v2.yaml) | 2026-08-26 | accepted | PracticeInputAuthorityV2 makes campaign habitation authoritative while preserving V1 bytes and granting no material eligibility | ADR240 |
| [ADR232](ADR232_neel_integration_program_architecture.yaml) | 2026-08-26 | accepted | Neel integration freezes predecessor contracts, governs source quarantine, and requires an emergent material causal architecture |  |
| [ADR231](ADR231_main_release_qualification.yaml) | 2026-08-26 | accepted | Main advances only through a Director-controlled release or critical-hotfix PR after an exact combined CI and uniquely named release qualification manifest |  |
| [ADR230](ADR230_exact_head_pr_and_dependabot_policy.yaml) | 2026-08-25 | accepted | Pull requests merge through one exact-head verifier, Dependabot separates trusted classification from verified merging, and GitHub PR settings are applied as a rollback-safe checked-in policy | ADR241 |
| [ADR229](ADR229_rust_gameplay_contract_authority.yaml) | 2026-08-25 | accepted | Rust owns the executable Neel gameplay contracts while versioned fixtures remain language-neutral behavioral authority |  |
| [ADR228](ADR228_relational_territory_dossier_contract.yaml) | 2026-08-23 | accepted | Relational Territory Dossier V1 is a language-neutral administrative projection contract, not a live game or persistence boundary |  |
| [ADR227](ADR227_practice_contract_groundwork.yaml) | 2026-08-24 | accepted | Practice Contract V1 is a pure, closed, language-neutral input and budget groundwork boundary with no live admission, execution, or persistence |  |
| [ADR226](ADR226_t3_synthetic_emergence_evidence_boundary.yaml) | 2026-08-23 | accepted | T3 emergence evidence is a downstream post-commit evaluator with exact language-neutral records, discrete output classification, scoped non-authorability audits, and synthetic groundwork that cannot claim a live membership observable befor… |  |
| [ADR225](ADR225_rust_schema_epoch_and_cutover_interlock.yaml) | 2026-08-24 | accepted | Rust schema migrations use babylon_state.schema_migration as one exact append-only version/checksum ledger, and Rust writer authority remains structurally unavailable until the separate cutover contract is complete |  |
| [ADR224](ADR224_bsl_causal_composition_contract.yaml) | 2026-08-23 | accepted | BSL rules declare causal role and evidence, production attribution is independently governed, restricted effects and rank-aware composition refusals are live, and successful ticks publish identity-free event-then-write audit receipts | ADR329 |
| [ADR223](ADR223_whole_tick_atomicity_world_hash.yaml) | 2026-08-23 | accepted | Rust adjudicates each weekly tick on a detached world, publishes graph, events, allocator state, and completed time only after total success, and names current in-memory identity with a versioned nominal world hash | ADR257 |
| [ADR222](ADR222_executable_bsl_phase_order.yaml) | 2026-08-23 | accepted | BSL rules execute on the governed 34-system causal spine: namespace homes and explicit boundary anchors compile before caller-state mutation, D16 orders only same-position ties, and the former global rule-ID sort retires |  |
| [ADR221](ADR221_game_first_refoundation_v4.yaml) | 2026-08-22 | accepted | Amendment AH — Game-First Refoundation: Constitution v4.0.0 makes emergent entertainment, expressive player agency, declared design liberties, decision-useful presentation, and behavioral historical benchmarks the governing product law whi… |  |
| [ADR220](ADR220_rust_owned_postgresql_persistence_boundary.yaml) | 2026-08-22 | accepted | Rust owns the authoritative engine-to-PostgreSQL boundary: connections, migration authority, typed committed-tick transactions, hydration, H3 codecs, and compatibility views. Python retains data-build, AI, document/wiki, external-API, and… | ADR240 |
| [ADR219](ADR219_exact_arithmetic_intrinsic_rider_train.yaml) | 2026-08-22 | accepted | The exact-arithmetic intrinsic rider train — sqrt/round-half-even/min/max/abs/clamp join the declarable set (Director ruling 2026-08-22): ADR188 Row 6's sqrt fallback rider taken, Row 3 landed (D70 resolved), Rows 4/5 superseded on #591 it… |  |
| [ADR218](ADR218_community_port_handoff.yaml) | 2026-08-22 | accepted | The Community @6.0 port train handoff (#667 Checkpoint A) — the BSL hyperedge lane live (#536 rider 3 taken): CanonicalState section 0x07 (the seventh listing) for hyperedge own-fields, the type-scoped enumerators, the query heads and own-… |  |
| [ADR217](ADR217_b3_wave1_null_hypothesis_viewer_handoff.yaml) | 2026-08-18 | accepted | The B3 wave-1 null-hypothesis viewer train handoff (issue #663, milestone Bevy B3 — Client Completion, plan docs/superpowers/plans/2026-08-17-b3-null-hypothesis-viewer.md rev 2) — 'watch the null hypothesis run': one bounded auto-run clock… |  |
| [ADR216](ADR216_kind_straddle_repair_ceremony.yaml) | 2026-08-18 | accepted | The 2026-08-18 kind-straddle repair ceremony (#491 T1, E-TYPE-040) — a night of escalating rulings resolving four real, pre-existing kind straddles the new arm found in committed content: repair-now+ceremony (Director popup) on previous-we… |  |
| [ADR215](ADR215_entity_voice_suite.yaml) | 2026-08-18 | accepted | The Entity's voice (#641): 19 new CC0 General MIDI SFX in two families (entity — the beast-engine's tick heartbeat + extraction bleed + dispossession + capital strike; resistance — the verb ladder + three intercept stingers) and 4 new enti… |  |
| [ADR214](ADR214_national_incidence_artifact_train.yaml) | 2026-08-17 | accepted | The #334 national-incidence artifact train (ADR171 Phase 0, ADR208 R29/C-12 flip) — three second-order, hand-maintained artifacts (ADR098/ADR121 disposition) land the per-county x pole poverty-incidence table the 2026-08-12 data-gap audit… |  |
| [ADR213](ADR213_intrinsic_host_train.yaml) | 2026-08-17 | accepted | The intrinsic-host train (#576) — RNG binding + exp/log dispatch closed, sqrt permanently OUT of scope (ADR188 Row 6, not deferred): the libm 0.2.16 (default-features=false) crossing for exp/log with per-intrinsic golden vectors (ADR176 r2… |  |
| [ADR212](ADR212_decomposition_controlratio_port_handoff.yaml) | 2026-08-17 | accepted | The Decomposition (@11.0) + ControlRatio (@12.0) joint port train handoff (Wave A, issue #591 family, umbrella #557, ADR208 R29/C-03, Checkpoint A campaign) — the two frozen Class-D systems land as TWO packs / TEN rules (decomposition.bsl:… |  |
| [ADR211](ADR211_solidarity_port_train_handoff.yaml) | 2026-08-17 | accepted | The Solidarity @8.0 port train handoff (Wave C, issue #605, umbrella #557, ADR208 R14 Checkpoint A) — SolidaritySystem ported as the single-rule solidarity.bsl pack (solidarity/p0-transmit) over a fresh 22-node/12-edge conformance world: t… |  |
| [ADR210](ADR210_checkpoint_a_campaign_rulings.yaml) | 2026-08-17 | accepted | The Checkpoint A campaign rulings — four same-day sittings (2026-08-17, following ADR208) clearing every Director gate on the seven unported Material Base systems: Community floors RE-DERIVE from #334 (promoted to campaign critical path; t… |  |
| [ADR209](ADR209_bsl_ergonomics_b.yaml) | 2026-08-17 | accepted | BSL surface-ergonomics Train B (issue #591 items 6/3/4) — the train record. Item 6: additive BslType::Real (byte-neutral, type tags are never hashed) plus a roster-scoped digest-inventory migration off verbatim-f64-in-int (six packs' prima… |  |
| [ADR208](ADR208_docket_sitting_2026_08_17.yaml) | 2026-08-17 | accepted | The 2026-08-17 batched docket sitting — thirty rulings clearing the Director-gate pileup (docket: reports/director-ruling-docket-2026-08-17.md, eight-agent sweep + same-day verification pass closing all six flagged evidence gaps): the fact… |  |
| [ADR207](ADR207_class_surface_ternary_port_handoff.yaml) | 2026-08-15 | accepted | The W10 class-surface ternary port handoff (ADR204 W10's second half, issue #588) — the measured (r, l, f) ternary landed on the Rust class surface as the nine-rule consciousness.bsl pack (p0-position … p8-dominant-worldview) over the cons… |  |
| [ADR206](ADR206_worldview_vocabulary_ceremony.yaml) | 2026-08-15 | accepted | The WorldView vocabulary ceremony (ADR204 W10's first train) — the WorldView defenum MINTED into the Rust closed BSL vocabulary as the second content-enum consumer of ADR195's enum deffield row, in the ruled member order REVOLUTIONARY / LI… |  |
| [ADR205](ADR205_t3_update_edge_parity_handoff.yaml) | 2026-08-14 | accepted | The T3 PR B handoff (Program 29, issue #560) — ADR198 R3's execution half: update-edge served through the SAME PendingWrite collect-then-apply machinery (the WriteTarget sum-type widening, D145 — a parallel batch declined because the batch… |  |
| [ADR204](ADR204_worldview_ternary_unification.yaml) | 2026-08-14 | accepted | The World-View Ternary unification — twelve Director rulings (W1-W12) from the 2026-08-14 live brainstorm on representing fascist/liberal/revolutionary in an ideologically principled way: unify onto spec 034's ruled (r, l, f) ternary (W1);… |  |
| [ADR203](ADR203_t3_edge_attribute_storage_handoff.yaml) | 2026-08-14 | accepted | The T3 PR A handoff (Program 29, issue #560) — full symmetric edge-attribute STORAGE on both GraphSubstrate backends (deffield rows per edge type, f64 binary64 lane, Currency storage still refused), the empty-elided fifth CanonicalState se… |  |
| [ADR202](ADR202_t4_curves_ruling_session.yaml) | 2026-08-14 | accepted | The T4 curves ruling session (Program 29, issue #561) — twelve rulings on the curves dossier (reports/p29-t4-curves-dossier-2026-08-12.md): the ADR188 Rows 7-8 estate UPHELD subject to one site reversal (Curve 5 ruled B — a magnitude-only… |  |
| [ADR201](ADR201_t2_edge_reads_handoff.yaml) | 2026-08-12 | accepted | The T2 slice-2 edge-reads handoff (Program 29, issue #559) — the dyadic edge read lane (edges, edge-between, field-of over an EdgeRef) served through the real run_once_into seam, hash-free by construction (all seven golden pins byte-identi… |  |
| [ADR200](ADR200_production_port_handoff.yaml) | 2026-08-12 | accepted | The Production port handoff (issue #565), fix round included — production.bsl's FIVE rules (p0-production-total-reset, p1-direct-production, p2-employed-routing, p3-employed-fallback, p4-extraction-intensity) land against production-confor… |  |
| [ADR199](ADR199_territory_port_handoff.yaml) | 2026-08-12 | accepted | The Territory port handoff (P27 PR B) — territory.bsl's five phase rules (p1-heat-dynamics, p2-eviction-pipeline, p3-spillover, p4-camp-decay, p4-penal-suppression) land against territory-conformance.bscn's twelve-territory/three-class wor… |  |
| [ADR198](ADR198_program29_substrate_widening_charter.yaml) | 2026-08-12 | accepted | Program 29 — The Substrate Widening: eight Director rulings chartering the lane-building program the adjudicated port-estate survey demands — D35/D65 edge-attribute storage ruled FULL SYMMETRIC (declared typed fields per edge type, same cl… |  |
| [ADR197](ADR197_bsl_query_evaluation_slice1_handoff.yaml) | 2026-08-11 | accepted | The BSL query-evaluation Slice-1 handoff (P27 Phase 2) — ⟨PR 5⟩'s Task 16 closes the loop on the four-slice cut (slice 1 complete: node-set query lane; slices 2-4 scoped not built, slice 4 Director-escalation-gated under III.7); the III.7… |  |
| [ADR196](ADR196_org_vocabulary_ceremony.yaml) | 2026-08-11 | accepted | The Phase-2 BSL vocabulary ceremony (Organization-as-game-object spec §1 Q1/Q15) — ONE mint-and-retire record per ADR176 (34) + ADR187 OQ-7: mints NodeType/ORGANIZATION, EdgeType/{MEMBERSHIP, PRESENCE, COMMAND, TRANSACTIONAL, SOLIDARISTIC,… |  |
| [ADR195](ADR195_enum_deffield_row.yaml) | 2026-08-11 | accepted | The enum deffield row — Director ruling (Organization-as-game-object spec §1 Q12, 2026-08-11, approved twice): a seventh <type-name> row, `enum`, joins the six D94 sealed — a content-declared closed enum's member, stored as the declared-or… |  |
| [ADR194](ADR194_director_rulings_batch2_2026_08_11.yaml) | 2026-08-11 | accepted | Director rulings batch 2026-08-11 (second batch today) — four items cleared, each presented with options plus a workforce recommendation and RULED by selecting the recommendation: audit Q3 (within-class wealth distribution, issue #491) rul… |  |
| [ADR193](ADR193_hypergraph_storage_swap.yaml) | 2026-08-11 | accepted | THE HYPERGRAPH-RS STORAGE SWAP — ADR179 T3 executed. babylon-graph's concrete storage now consumes hypergraph-rs for the native-hyperedge half behind a new CanonicalState sibling trait (four listing methods + one shared provided encoder —… |  |
| [ADR192](ADR192_relation_state_delegated_ruling.yaml) | 2026-08-11 | accepted | RELATION STATE — the edge/hyperedge field-storage escalation (III.7) DELEGATED by the Director ("I'm going to delegate this decision to you. I trust you. You know Babylon well.") on the criterion "pick whatever is most ideologically rigoro… |  |
| [ADR191](ADR191_director_rulings_batch_2026_08_11.yaml) | 2026-08-11 | accepted | Director rulings batch 2026-08-11, eleven items across the storage-swap, BSL Phase-1-review and B1-client lanes: the hypergraph-rs sibling push APPROVED and ALREADY EXECUTED (983d959..ab558f0), discharging the storage-swap plan's first blo… |  |
| [ADR190](ADR190_oq5_restore_mutual_aid_ruling.yaml) | 2026-08-10 | accepted | OQ-5 RULED 2026-08-10 by correcting the question: the aid stem is MUTUAL AID first — invariant write = meeting immediate needs; gameplay function = the mass-line recruitment channel among the MOST OPPRESSED strata (the pool Proper Activism… |  |
| [ADR189](ADR189_amendment_ag_attributed_membership_lattice_instances.yaml) | 2026-08-10 | accepted | Amendment AG (v3.2.0) — Attributed Membership + Lattice Instances: the (member, hyperedge) incidence pair becomes a first-class attributed membership with typed, hash-covered payload fields (dyadic-edge landing REJECTED for re-exposing the… |  |
| [ADR188](ADR188_intrinsic_rider_slate_dispositions.yaml) | 2026-08-10 | accepted | The intrinsic-cap rider slate DISPOSED 2026-08-10: transcendental cap stays {exp, log} (Director-affirmed as the operative membership; r21 pins the crossing mechanism); two non-transcendental housekeeping riders enter (floor/trunc demotion… |  |
| [ADR187](ADR187_article_v_3x3_ratified.yaml) | 2026-08-10 | accepted | The Article V 3x3 RATIFIED — Director approved the workforce draft 2026-08-10: aid hosts BUILD (with expropriate + restore), column reading confirmed (whose state the motion writes), funding cell EMPTY BY DESIGN (replenishment = system con… |  |
| [ADR186](ADR186_bevy_cutover_amendment_af.yaml) | 2026-08-10 | accepted | Amendment AF — The Bevy Cutover, Director rulings 2026-08-10 (R1–R10): Bevy replaces the Rust/Ratatui client outright — Textual-deletion precedent, no deprecation window, no dual-client period (R1); the engine lane (P27 Phase 2) and the cl… |  |
| [ADR185](ADR185_director_rulings_2026_07_31.yaml) | 2026-07-31 | accepted | Director rulings 2026-07-31, seven reserved decisions cleared in one sitting: the national partition is STRUCTURAL — distinct class nodes per (county, pole), because a weighted membership puts every class node in a mixed county into BOTH p… |  |
| [ADR184](ADR184_capacity_belongs_to_organizations.yaml) | 2026-07-30 | accepted | Director ruling 2026-07-30: CAPACITY BELONGS TO ORGANIZATIONS. K shipped in #454 with no owner — a bare budget map whose module doc said "the state" eleven times while Candidate carried a target and NO ACTOR, an action aimed at someone and… |  |
| [ADR183](ADR183_get_it_right_in_rust.yaml) | 2026-07-30 | accepted | Director ruling 2026-07-30: GET IT RIGHT IN RUST. The frozen Python engine is a contract source for STRUCTURE and ORDERING, not a correctness oracle for adapters that were never fed or gates that were never called (R1); census defects are… |  |
| [ADR182](ADR182_derivation_inspector_rulings.yaml) | 2026-07-30 | accepted | Director rulings 2026-07-30 (fifth batch — the derivation inspector + two gate-topology calls): the BSL write log SHIPS on a closing Phase-2 window while its diff UI stays schedule-flexible (R1); the exploitation chain's STRUCTURE is publi… |  |
| [ADR181](ADR181_ci_synergy_rulings.yaml) | 2026-07-30 | accepted | Director rulings live session 2026-07-30 (fourth batch — the CI synergy train): ALL audit recommendations APPROVED via the interactive question flow — Copilot harvest protocol becomes merge-precondition law in CLAUDE.md + copilot-instructi… | ADR241 |
| [ADR180](ADR180_gate_clearing_rulings_batch.yaml) | 2026-07-30 | accepted | Director rulings live session 2026-07-30 (third batch — the gate clearing, all 24 remaining reserved calls): Constitution v3.0.1 APPROVED+merged (#420); COMPETITION gets a CHARTERED PRODUCER (Rust-side, readers go live); community tier WAI… |  |
| [ADR179](ADR179_topology_spine_director_rulings.yaml) | 2026-07-30 | accepted | Director rulings live session 2026-07-30 (topology spine batch, dossier §8): ADJACENCY derived NOW and FULLY LIVE from the pinned TIGER estate (physics change, declared baseline ceremony — Lane D unblocked); the two hashes KEEP BOTH with h… |  |
| [ADR178](ADR178_calibration_class_and_cooptation_ownership.yaml) | 2026-07-30 | accepted | Director rulings live session 2026-07-30 (research-driven batch): historical figures CALIBRATE BUT NEVER STIPULATE (the class-of-question answer under ADR172 ruling 5 — envelopes/priors/validation targets yes, in-mechanic thresholds never)… |  |
| [ADR177](ADR177_verb_matrix_ratified_main_ruleset.yaml) | 2026-07-30 | accepted | Director rulings live session 2026-07-30: Article V verb 3x3 RATIFIED AS DRAFTED (Iskra double cell stands, funding cell declared-empty until rulings 14/38) — G3 unblocked; branch-protection split (dev manual discipline, main = the whole o… |  |
| [ADR176](ADR176_director_rulings_batch_gds_dispositions.yaml) | 2026-07-29 | accepted | The Game Design Standard rulings batch (Director live session 2026-07-29 evening): 38 rulings closing the Standard S11 Decision Queue — Long Containment named sixth ending; George Jackson routes to RED_OGV named plainly; three crisis-sover… |  |
| [ADR175](ADR175_emergence_extension_logging_phi_sign.yaml) | 2026-07-29 | accepted | Second disposition batch (Director 2026-07-29 PM): ADR173 emergence treatment EXTENDED to all confirmed imposed-form sites (derive-at-port, per-family Director review); logging delegated with agent-observability as the acceptance criterion… |  |
| [ADR174](ADR174_python_glue_boundary_criterion.yaml) | 2026-07-29 | accepted | Refoundation boundary criterion clarified (Director 2026-07-29): Rust owns the calculation-heavy core (tick loop, math, BSL host); Python continues as the glue language (DB connections, external API clients, own API serving, AI/ollama brid… |  |
| [ADR173](ADR173_audit_and_stops_dispositions.yaml) | 2026-07-29 | accepted | Ratification-day follow-on dispositions: survival-curve emergence Rust/BSL-only (Python freezes with the imposed logistic as honest reference; steepness becomes actual within-class wealth dispersion); endgame outcome-equality assertions re… |  |
| [ADR172](ADR172_amendment_ae_refoundation_ratified.yaml) | 2026-07-29 | accepted | Amendment AE ratified (v3.0.0) — The Refoundation: Rust engine language + BSL formalism re-opening; Amendment D ruled NATIVE HYPEREDGE same-session (D-1..D-7, PR #353); phi_hour clamp fix authorized (2nd Phase-0 fix, Director-gate PR); RNG… |  |
| [ADR171](ADR171_national_question_rulings.yaml) | 2026-07-28 | accepted | The National Question ruled (over reports/national-oppression-proposal.md, the 13-agent adversarially-reviewed program): MIM+MLP non-contiguous line, B+C+I named-nations partition with declared overlap policy, E-primary/Lambda-secondary/br… |  |
| [ADR170](ADR170_tension_lens_ruling.yaml) | 2026-07-28 | accepted | The map tension lens is county_extraction (Fundamental Theorem localized): Director-ruled slate — Candidate 1 principal (w=(b-a)/(a+b) vs US-internal ratio-of-sums theta), candidates 2/3 shadow-chartered (C3 blocked on county adjacency, C2… |  |
| ADR169 | 2026-07-28 | accepted | P26 U5g + U6 phase 2 + train closure: Vol2 composer closes ADR162's inert half (interactive hex hydration + honest TIGER-absent degradation); trade surfaces render in BOTH Archive clients through the generic subject seam (no new Host metho… |  |
| ADR168 | 2026-07-27 | accepted | P26 U5f — tariff/duty/tax trade levers through the P25 Policy gauntlet: PolicyAxis.TRADE_TARIFF joins the regulatory-redistributive set (LEGISLATE motions run the same preemption/judicial/capital-strike gauntlet, reform ceiling included —… |  |
| ADR167 | 2026-07-28 | accepted | P26 U5a-d — the sigma-composition Phi-attribution estate LIVE: Amin/Wallerstein/MIM + zero-CORE-OUTFLOW Ricci evidence ground the three-tier rule (CORE=0, SEMI damped by data-derived w_semi=0.7395, PERIPHERY undamped); fact_ricci_unequal_e… |  |
| ADR166 | 2026-07-27 | accepted | P26 U5e — transport substrate slice 1 (spec-108 under ADR165): TransportSystem @9.5 DEFAULT-OFF (33->34 systems, byte-identical baseline verified), CorridorMesh pure view over the existing infrastructure DTOs (+conductivity/+adjust_link_co… |  |
| ADR165 | 2026-07-27 | accepted | P26 Director rulings (IX.5, 2026-07-27): Phi-attribution = Option C sigma-gradient composition; core-bloc drain grounded via Amin/Wallerstein/MIM internal-colonies research pass (48.5% core share NOT re-affirmed); india grounded + latin_am… | ADR334 |
| ADR164 | 2026-07-27 | accepted | P26 U6 phase 1 — Archive trade surfaces, backend seam only: TradeBlocView (kind="trade") joins the ProjectionRecord union with CountyExposureShare/TradeBlocPhiShare rows; pure projectors project_trade_bloc/project_trade_overview fold Trade… |  |
| ADR163 | 2026-07-27 | accepted | P26 U3 — freight + bloc grounding: FAF5.7.1 state-level freight folded to per-node annual tons as the hand-maintained faf_bloc_trade_tons artifact (ADR121 pattern; zone 806 EXCLUDED rather than conflating India+Middle East — india/russia_c… |  |
| [ADR162](ADR162_p26_u2_interactive_trade_parity.yaml) | 2026-07-27 | accepted | P26 U2 — interactive trade parity: TradeWiring seam in game/trade.py carrying the four spec-101 phi-distribution gate inputs + simulated_year + optional vol2_step into every GameSession.advance_tick (runner-twin stamping, DRAIN_EDGE rows f… |  |
| [ADR161](ADR161_p26_u1_sigma_gradient_spec.yaml) | 2026-07-27 | accepted | P26 U1 — spec-107 sigma-gradient authored (Program 10 ratified 2026-07-08, spec finally written): pure-math domain/economics/sigma/ package (OCC K/v, capital intensity K/L, Pasinetti vertically-integrated labor content, z-score + explicit-… |  |
| [ADR160](ADR160_p26_international_trade_charter.yaml) | 2026-07-27 | accepted | Program 26 — International Trade charter (Director reopening 2026-07-27, supersedes the 2026-07-20 deferral whose Vol-I/II preconditions were already met by the 2026-07-21 cascade): the spec-101 trade surface is live ONLY on the headless b… |  |
| [ADR153](ADR153_soundtrack_estate.yaml) | 2026-07-27 | accepted | The soundtrack estate: 13 CC0 tracks in 5 suites (~29 min) at src/assets/music/ — pure compose() modules against a deterministic composition kit (canonical ordering identical to the SFX renderer, RPN ±12 bends, tempo maps, markers); the un… |  |
| [ADR152](ADR152_interface_sfx_suite.yaml) | 2026-07-27 | accepted | The interface SFX suite: 39 CC0-licensed General MIDI interface sounds (ui 10 / state 8 / alert 6 / stinger 10 / endgame 5 — one per canonical outcome) generated deterministically from src/assets/sfx/manifest.toml by a strict-typed Pydanti… |  |
| [ADR151](ADR151_agentic_engineering_model.yaml) | 2026-07-27 | accepted | The Agentic Engineering model (BD directive 2026-07-27, in-session): names + ratifies the project development model — a human DIRECTOR who steers direction and holds SOLE, reserved authority over the ideological/theoretical line (Article-I… |  |
| [ADR150](ADR150_raster_cutover.yaml) | 2026-07-27 | implemented | The Raster Cutover charter (BD interview rulings BD-1..BD-10, 2026-07-27): Rust/Ratatui client IS v1.0's terminal Archive client, in-tree at rust/ (supersedes the extraction ruling for client crates only); 3D lane chartered v1.0-BLOCKING (… |  |
| [ADR140](ADR140_p25_u13_electoral_goldens.yaml) | 2026-07-27 | accepted | P25 U13 — The five electoral goldens + the step()-parity carriers + the golden ceremony (§5.5): WorldState.superstructure_registers (11 registers, models/superstructure.py canonical tuple; electoral_derecognized joins the sentinel owner ma… |  |
| [ADR139](ADR139_p25_u12_conjunctures_governance_endgame.yaml) | 2026-07-27 | accepted | P25 U12 — Conjunctures + governance endgame + the Third-Worldist ledger (§3.4/§3.5/§4): popular-front conjuncture (one consolidation-pressure measure, two adapters; forced arm on EVERY line, commit arm accrues CO_OPTIVE dependence); the AD… |  |
| [ADR138](ADR138_domain_contracts.yaml) | 2026-07-23 | accepted | Ledger DOMAIN contracts: lift the models/types.py range contracts (+ the FIPS/H3 format regexes duplicated across 7 migrations) into single PostgreSQL CREATE DOMAIN objects — 4 numeric (probability/currency/ratio/labor_hours, bounds CODEGE… |  |
| [ADR137](ADR137_p25_u11_doctrine_fork.yaml) | 2026-07-22 | accepted | P25 U11 — The Doctrine Fork: reformist trunk REPLACED by five electoral stances under trade_unionism (abstention_boycott / class_struggle_elections / entryism / independent_ballot_line / governance_road), ALL with ZERO acquisition tag_delt… |  |
| [ADR136](ADR136_p25_u10_electoral_system.yaml) | 2026-07-22 | accepted | P25 U10 — ElectoralSystem @17.45 (the clocked ambient machine, 33rd system): per-sovereign election clock (cycle_ticks by ADMINISTERS-DAG depth); turnout law over allegiance masses (turnout_share/competitiveness kernels) w/ ξ_t only at rec… |  |
| [ADR135](ADR135_p25_u9_policy_system.yaml) | 2026-07-22 | accepted | P25 U9 — PolicySystem @17.47 (LEGISLATE resolver + reform ceiling, 32nd system): agenda register drains through the §2.4 gauntlet — preemption on the first-ever ADMINISTERS edge, judicial strike-down off the first-ever Institution node, fu… |  |
| [ADR134](ADR134_p25_u8_allegiance_valve.yaml) | 2026-07-22 | accepted | P25 U8 — AllegianceSystem @17.42 (THE VALVE, 31st system): allegiance drift + hope field H(c) + the FIRST Agitation→Organization conversion pathway throttled by (1−v·H) (TRAP 1 discharged, router untouched); parties-exist guard proves qa b… |  |
| [ADR133](ADR133_p25_u7_pure_politics_kernel.yaml) | 2026-07-22 | accepted | P25 U7 — pure politics kernel: formulas/politics.py (valve law, hope field with counterfactual sigmoid gain, funding identity/reform ceiling, delivery ratio+gap, derived platform vector, interest fit); four property laws pinned in pure for… |  |
| [ADR132](ADR132_p25_u6_electoral_faction_seeding.yaml) | 2026-07-22 | accepted | P25 U6 — spec-070 ELECTORAL faction seeding / FACTION honest-empty repair: seed re-keyed res-7 H3 → county FIPS; FR-039 electoral component REAL (MIT Election Lab 2024, ADR049 ratified, committed artifact mit_countypres_rep_share); SOV_USA… |  |
| [ADR131](ADR131_p25_u5_electoral_fixture.yaml) | 2026-07-22 | accepted | P25 U5 — electoral fixture scenario: four NPC PoliticalFactions (duopoly machines + latent socdem/fascist currents), finance-donor Business, MEMBERSHIP class-base edges (L-PRZ terrain in miniature), TRANSACTIONAL donor-dependence flows; bu… |  |
| [ADR130](ADR130_p25_u4_organization_component_port.yaml) | 2026-07-22 | accepted | P25 U4 — OrganizationComponent carried task discharged: shim + lazy PEP-562 loader + 274-line suite DELETED; capacity contract re-pinned on the Organization entity (defaults/bounds/immutability/JSON + graph round-trip incl. the from_graph… |  |
| [ADR129](ADR129_p25_u3_political_form_opposition.yaml) | 2026-07-22 | accepted | P25 U3 — political_form joins the opposition catalog (19th binding): self-organization ⇄ representation, shadow-first (ADR127 launch ruling; declared promotion ceremony at U10); measure reads new GraphInputs.political_labor_share (None → h… |  |
| [ADR128](ADR128_p25_u2_event_vocabulary.yaml) | 2026-07-22 | accepted | P25 U2 — electoral event vocabulary: 13 EventTypes (84→97), typed payloads, builders 64→77, derived severity for every member (taxonomy 47→60; ELECTIONS_SUSPENDED terminal-adjacent critical; POPULAR_FRONT_CALLED pattern over BIFURCATION_TH… |  |
| [ADR127](ADR127_p25_political_superstructure_charter.yaml) | 2026-07-22 | accepted | Program 25 — The Political Superstructure (electoralism) chartered as the one engine train on feature/political-superstructure off dev e0ece454; ADR block 127-139 claimed; 13-unit train ratified from the 5-agent launch recon (U1 defines /… |  |
| [ADR126](ADR126_bd_ruling_batch_2026_07_22.yaml) | 2026-07-22 | accepted | BD ruling batch 2026-07-22 (in-session directives, executed under delegated autonomy): (1) adversary-train merge to dev AUTHORIZED — landing executed by the train-owner session, W1-W5 each opus-reviewed; (2) the Electoral Question §7 rulin… |  |
| [ADR125](ADR125_t3_gap_projections.yaml) | 2026-07-22 | accepted | T3 Gap Projections (Program 24 spine-C): five new Archive projection modules (economy, field-state, balkanization faction, chronicle event-anchoring, hex habitability) close the four remaining WO-52b/test-port-ledger LOUD gap rows; two Vol… |  |
| [ADR124](ADR124_vol2_u8_monitoring.yaml) | 2026-07-21 | accepted | Vol II Circulation program U8 (Monitoring, lane/vol2-circulation): audited what the program's new opposition bindings/GraphInputs fields/catalog artifact/gate satisfiers actually have on a wire today — the four shadow GraphInputs ratios an… |  |
| [ADR123](ADR123_vol2_u4_light_the_step.yaml) | 2026-07-21 | accepted | Vol II Circulation program U4 (Light the step, lane/vol2-circulation): Vol2CirculationStep.step() reconciled per U1's disposition (ADR120) — reads/writes county-grain v on eligible NodeType.TERRITORY nodes instead of never-stamped NodeType… |  |
| [ADR122](ADR122_vol2_u3_truth_in_the_tick.yaml) | 2026-07-21 | accepted | Vol II Circulation program U3 (Truth in the tick, lane/vol2-circulation): replaced the three confirmed stubs in _compute_county_circulation_state (always-balanced ReproductionBalance/ReproductionAnalysis hardcode, DepreciationFundState reb… |  |
| [ADR121](ADR121_vol2_u2_lodes_data_path.yaml) | 2026-07-21 | accepted | Vol II Circulation program U2 (Data path, lane/vol2-circulation): raw hex-resolution LODES OD .csv.gz (lodes_commute_matrix.py's actual read source — distinct from the already-registered county-grain fact_lodes_commuter_flow / block-grain… |  |
| [ADR120](ADR120_vol2_u1_activation_audit.yaml) | 2026-07-21 | accepted | Vol II Circulation program U1 (Activation audit + §2b/§2d disposition, lane/vol2-circulation): re-verified the 2026-07-19 dormancy map on dev tip 84d8405a (vol2_circulation.py:164 HEX query, economic.py:157/174-178/85 four-key gate, postgr… |  |
| [ADR118](ADR118_vol1_u5_headless_parity.yaml) | 2026-07-21 | accepted | Vol I U5 — Headless-runner parity (ADR written mechanically at cascade merge from lane commit 4627fc23; the lane shipped the unit without its ADR): _build_economics_overrides wires create_vol1_services AND create_circulation_services insid… |  |
| [ADR117](ADR117_vol1_u2_fundamental_theorem.yaml) | 2026-07-21 | accepted | Vol I U2 — The Fundamental Theorem, computed: Phi = Wc - Vc per class/county via new compute_fundamental_theorem(wage_value_id_pairs) (domain/dialectics/instances/value_form.py), reusing the wage opposition's existing (w_paid, v_produced)… |  |
| [ADR116](ADR116_vol1_u1_activation_audit.yaml) | 2026-07-21 | accepted | Vol I U1 Activation audit re-verified on lane HEAD (84d8405a, post-ADR103 contract commit): every §2 dormancy claim confirmed with line-number drift only (ReserveArmySystem :72, DispossessionEventSystem :75, territory.py :212 comment uncha… |  |
| [ADR115](ADR115_vol1_u9_monitoring.yaml) | 2026-07-21 | accepted | Vol I U9 — Monitoring (program-closing unit): four Feature 021 Territory fields (reserve_ratio/foreclosure_rate/eviction_rate/displacement_rate) that U3 finally activates get their first-ever seam-registry rows; three new liveness-registry… |  |
| [ADR114](ADR114_vol1_u8_defines_sweep.yaml) | 2026-07-21 | accepted | Vol I U8 — Defines sweep: every field in ReserveArmyDefines/DispossessionDefines/WorkingDayDefines now names its exact file:function consumer (mirroring the capital_vol3.py citation convention). Full grep audit of every U1-U7 commit for ha… |  |
| [ADR113](ADR113_vol1_u7_sentinels.yaml) | 2026-07-21 | accepted | Vol I U7 — Sentinels (scoped): new babylon.sentinels.formula_registration family closes the "inert family sees the registration as a satisfied reference" gap for FormulaRegistry entries (labor_aristocracy_ratio / is_labor_aristocracy genui… |  |
| [ADR112](ADR112_vol1_u6_oppositions.yaml) | 2026-07-21 | accepted | Vol I U6 — Oppositions: lights the three ADR103-reserved production-layer bindings (value_usevalue Ch.1, labor_laborpower Ch.6, absolute_relative_surplus Chs.10/12/15), shadow-first, with two new GraphInputs ratio fields (wealth_subsistenc… |  |
| [ADR111](ADR111_vol1_u4_working_day.yaml) | 2026-07-21 | accepted | Vol I U4 — The working day wired into consciousness: new domain.economics.working_day.resolve_working_day_visibility_modifier bridges services.productivity_data_source (the FRED OPHNFB+HOANBS adapter, its FIRST production reader) through D… |  |
| [ADR110](ADR110_vol1_u3_accumulation_loop.yaml) | 2026-07-21 | accepted | Vol I U3 — The accumulation loop: organic composition (ValueTensor4x3, QCEW-populated) wired through a new DefaultAccumulationLoopCalculator into ReserveArmyDynamics flows into a real, derived reserve_ratio/reserve_army_stock producer on t… |  |
| [ADR109](ADR109_wiring_doctrine.yaml) | 2026-07-21 | accepted | The Wiring Doctrine RATIFIED (owner 2026-07-21): wiring = a typed motion in one of the three moduli (W-C dataflow / W-hex-D opposition / W-G scale adjunction / W-P projection / W-A4 conservation closure), entered through declared data, clo… |  |
| [ADR108](ADR108_windows_portability_horizon.yaml) | 2026-07-21 | accepted | Amendment AA / Constitution v2.15.0 — Portability Horizon (BD-directed 2026-07-21): Windows = BINDING post-1.0.0 requirement, activated on concept-proven BD ruling; lane 1 WSL2 (existing flake channel promoted workaround→supported + doctor… |  |
| [ADR107](ADR107_corpus_canon_apocrypha.yaml) | 2026-07-21 | accepted | Corpus canon + apocrypha class (BD-ruled 2026-07-21): allow-list Mao/Fanon/Stalin/Lenin/Che/African-natlib/BPP/Sakai/Hickel/MIM(+P) + ruling-8 extensions Cope/Marini/J.Smith/MIM-Theory-#1(pending re-OCR)/MIWS-csdraft/Federici+Mies (canon f… |  |
| [ADR106](ADR106_determinism_boundary.yaml) | 2026-07-21 | accepted | Determinism boundary (v1.0.0 program): econophysics citation rule — Farjoun-Machover/Classical-Econophysics cited for distribution SHAPE (invariants/calibration) only, never a stochastic runtime sampler, all randomness through SimulationCo… |  |
| [ADR105](ADR105_inference_lane_v1_amendments.yaml) | 2026-07-21 | accepted | Inference-lane v1.0 amendments (amends ADR096 D5; corpus ships): embeddings = embeddinggemma-300m/768-dim BOTH lanes (Ollama default + @cf/google/embeddinggemma-300m), retiring bge-m3(1024)/bge-base as never-implemented against the baked v… |  |
| [ADR104](ADR104_nix_bootstrap_installer.yaml) | 2026-07-21 | accepted | Installer = nix bootstrap (amends ADR094; BD cluster-A rulings 1-2, 2026-07-21): install.sh now INSTALLS Nix for the player (Determinate installer, consent-gated) — reverses ADR094's refusal clause; Nix is the MEANS of one-script Ubuntu/De… |  |
| [ADR103](ADR103_vol1_vol2_contract_commit.yaml) | 2026-07-21 | accepted | Capital Vol I ∥ Vol II contract commit (T1.0 fork gate, v1.0.0 Playable Archive program): VOL_I/VOL_II_RESERVED_OPPOSITIONS exported from dialectics catalog (value_usevalue/labor_laborpower/absolute_relative_surplus + circulation/realizati… |  |
| [ADR102](ADR102_environment_sovereignty.yaml) | 2026-07-21 | accepted | Environment sovereignty (BD-directed, Amendment Z / v2.14.0): devshells vendored into babylon's own flake.nix (default + dataBuild; same locked nixpkgs rev — store paths unchanged; rev-pinned nixpkgs-data carries the sqlite-3.53.1 interpre… |  |
| [ADR101](ADR101_narrator_seam_consolidation.yaml) | 2026-07-20 | accepted | Narrator seam consolidation (BD-directed, executes past the ADR096-inference-lane plan's quarantine): legacy LLMProvider/MockLLM/DeepSeek/WorkersAI stack + LLMConfig chat lane DELETED (git history = archive); babylon.intelligence.providers… |  |
| [ADR100](ADR100_pydantic_ai_adoption.yaml) | 2026-07-20 | accepted | Pydantic AI as canonical LLM SDK (Amendment Y, v2.13.0): pydantic-ai-slim[openai] 2.14 replaces the hand-rolled DeepSeek/WorkersAI chat clients (one PydanticAIChatClient, ModelFactory test seam, fresh model per generate() — event-loop-stal… |  |
| [ADR099](ADR099_archive_stack.yaml) | 2026-07-20 | accepted | Program 24 (The Archive) stack ADR: spike-evidenced TUI pins — Textual >=8.2,<8.3 direct (hover/palette/theme verified, 10k fuzzy 56.9ms), fenced-directives-ONLY markdown pipeline on markdown-it-py 4.2 (paired container tokens break the 8.… |  |
| [ADR098](ADR098_parquet_canonical_reference.yaml) | 2026-07-20 | accepted | Parquet-canonical reference pipeline EXECUTED (Phase 6 cutover, #46): per-table parquet sources + schema.sql canonical, the SQLite reference DB a deterministic sha-pinned BUILD PRODUCT (double-build byte-identical on sqlite 3.53.1, product… |  |
| [ADR097](ADR097_render_seam.yaml) | 2026-07-20 | accepted | The render seam under Amendment W: glyph canon (Tier 0) as the design target rather than the fallback (the entire fleet including GNOME Terminal/VTE and Windows Terminal has no pixel protocol -- everything the game communicates is communic… |  |
| [ADR096](ADR096_inference_lane_mechanics.yaml) | 2026-07-20 | accepted | Inference lane mechanics under Amendment V: bundled CPU llama-server over Ollama as the local default (loopback-only, lifecycle owned by the babylon process, one binary serving /v1/chat/completions and /v1/embeddings from sha256-pinned loc… |  |
| [ADR095](ADR095_packaging_train.yaml) | 2026-07-20 | accepted | The Packaging Train opening moves: the babylon CLI entry-point contract ([project.scripts] babylon = babylon.cli:app with subcommands play/doctor/login/telemetry/self-update/uninstall), the dependency extras split (server extra absorbs ans… |  |
| [ADR094](ADR094_nix_channel_deployment.yaml) | 2026-07-20 | accepted | Nix Player Channel deployment mechanics under X.8: ed25519 narinfo-signing keypair (secret to CI only, public key baked into install.sh CACHE_KEY), cache.babylon.percypedia.biz custom-domain target served through the cache-worker front doo… |  |
| [ADR093](ADR093_amendments_v_w_x.yaml) | 2026-07-20 | accepted | Amendments V/W/X (CONSTITUTION v2.12.0, owner-ratified 2026-07-20): V = narrator-only AI (no LLM in the input path, Amendment I superseded-in-part; local-first provider stack) + transport-generalized client contract (in-process/HTTP/file m… | ADR329 |
| [ADR092](ADR092_us_county_seed_artifact.yaml) | 2026-07-20 | accepted | USScenario reads the committed, hash-stamped county-seed artifact (src/babylon/data/game/us_county_territories.json, schema_version 2, 3153 FIPS-sorted counties, content_hash 3cd1d1d9...) instead of the reference DB at build time -- determ… |  |
| [ADR091](ADR091_scale_lattice_amendment_u.yaml) | 2026-07-19 | accepted | Amendment U — spatial scale ladder codified as a LATTICE (county atom; CZ/MSA/state parallel county-aggregations, only state nests into nation); CZ rung grounded in the new bridge_county_cz ERS-1990 artifact; MSA rung on the existing dim_m… |  |
| [ADR090](ADR090_qa_regression_modernization.yaml) | 2026-07-20 | accepted | qa:regression modernized from a silent-blind byte-identical gate into a declared-and-proved one: E1 ScenarioCoverage/CoverageGap declarations (sentinel-enforced, static + dynamic-truth), E2 two new county-bearing canonical scenarios (singl… |  |
| [ADR089](ADR089_vol3_money_scissors.yaml) | 2026-07-19 | accepted | Volume III Money wired live through the Value-Price Scissors: the dormant Vol III estate connected via calculator_overrides + a new NationalFinancialParameters graph publication + a monetary anchor, four new bound oppositions (catalog 6->1… |  |
| [ADR088](ADR088_sentinel_error_classes.yaml) | 2026-07-18 | accepted | Six named sentinel error classes ship: liveness (correct-but-inert, computed-but-never-consumed), aggregation (intensive-aggregation), coupling (undeclared-coupling, both directions), gate-blindness extending the coverage sentinel, and sur… |  |
| [ADR087](ADR087_mass_work_solidarity_producer.yaml) | 2026-07-19 | accepted | Wire the org->class SOLIDARITY producer for real (Unit 6, ADR073/ADR085 write side): EDUCATE/PROPAGANDIZE/PROVIDE_SERVICE create-or-strengthen a MASS_LINK-amplified edge (engine/actions/_mass_work.py), DoctrineSystem decays it per tick, Co… |  |
| [ADR086](ADR086_business_seeding.yaml) | 2026-07-19 | accepted | Seed real-QCEW Business organizations into the canonical playable scenarios (us_nationwide + wayne_county): a committed, hash-stamped deterministic seed artifact (business_seeds.json) generated from fact_qcew_annual PRIVATE-sector employme… |  |
| [ADR085](ADR085_retire_org_solidarity_mass_link.yaml) | 2026-07-18 | accepted | Retire the org-sourced MASS_LINK solidarity-transmission branch (DoctrineSystem Unit 6b, ADR073): the only reachable path was a fabricated test fixture — no verb or system ever creates an organization-sourced SOLIDARITY edge — so the read-… |  |
| [ADR084](ADR084_retire_dead_models.yaml) | 2026-07-18 | accepted | Constitution III.10 formal retirement of dead speculative constructs: KeyFigure (model + WorldState field + to_graph/from_graph plumbing + identify_key_figures + bound-invariant + vocabulary model-fields row) and community_composition() re… |  |
| [ADR083](ADR083_bifurcation_county_fips_fix.yaml) | 2026-07-18 | accepted | Blocker I-2: BifurcationRiskCalculator read a flat "territory" key no producer writes (real field is "county_fips") — solidarity density was silently 0.0 and the agitation-fallback legitimation path silently unreachable for every county in… |  |
| [ADR082](ADR082_consciousness_bifurcation_recoupling.yaml) | 2026-07-18 | accepted | Consciousness recoupling: a positive wage-value balance redirects agitation to the CHAUVINIST pole instead of gating it to zero — balance SIGN drives bifurcation direction, /balance/ drives intensity, with a deliberately non-monotonic Gaus… |  |
| [ADR081](ADR081_declarative_system_ordering.yaml) | 2026-07-18 | accepted | spec-116 systems-dedup Phase 4 — Declarative tick ordering: each System declares partition/position ClassVars; simulation_engine DERIVES _DEFAULT_SYSTEMS + the three spec-056 partition frozensets from them (was a hand-ordered list + three… |  |
| [ADR080](ADR080_redogv_domestic_sovereign_fallback.yaml) | 2026-07-17 | accepted | Task R — RED_OGV seed repair: FR-040b domestic-sovereign fallback narrows SOV_EXTERIOR_NULL to genuine exterior nodes, unblocking the inert web-session sovereignty layer (RED_OGV / REVOLUTIONARY_VICTORY / UPHOLD reachability) |  |
| [ADR079](ADR079_playability_spine.yaml) | 2026-07-17 | accepted | Program 24 sub-project 1 — The Playability Spine: fixed 100-year (5200-tick) campaign horizon replaces adjudicated endgame termination; the five terminal outcomes (REVOLUTIONARY_VICTORY, ECOLOGICAL_COLLAPSE, FASCIST_CONSOLIDATION, RED_OGV,… |  |
| [ADR078](ADR078_market_correction.yaml) | 2026-07-17 | accepted | Program 23 Phase 2 — THE CORRECTION: price_value PROMOTED to canonical (crisis competes for principal contradiction); the snap fires on unserviceable fictitious overhang (serviceability = base + slope×profit_rate, honest-None fallback) int… |  |
| [ADR077](ADR077_market_scissors.yaml) | 2026-07-17 | accepted | Program 23 — Market Scissors: price⟷value as the sixth (first SHADOW) opposition on the generic BoundOpposition.shadow mechanism (the reusable ADR072 slice, Amendment T untouched); MarketScissorsSystem @17.8 (30th system) evolves national… |  |
| [ADR076](ADR076_parquet_artifacts.yaml) | 2026-07-17 | accepted | Parquet/CSV reference-data artifact program (rulings R1-R5 executed): per-table hashed artifacts with the repo-root data-artifacts.yaml successor registry (catalog->manifest atomic demotion handoff), tools/make_data_artifacts.py generator… |  |
| [ADR075](ADR075_data_constitution.yaml) | 2026-07-16 | accepted | Program 21 — the Data Constitution: per-table lineage registry in data-catalog.yaml enforced by a two-tier catalog sentinel (static path/parity checks in the fast-gate; catalog<->DB bijection + KEEP-emptiness law in the refdata lane), the… |  |
| [ADR074](ADR074_test_estate_sharpening.yaml) | 2026-07-16 | accepted | Test-estate sharpening: tier discipline (dev fast/loud, main heavy), digest-stamped concurrent DDL, first-party deprecation-as-error, emergent-endgames testing corollary (outcomes = fixture vehicles, never asserted subjects), declared-synt… |  |
| [ADR073](ADR073_doctrine_system.yaml) | 2026-07-15 | accepted | The DoctrineSystem (Doctrine Tree, Wave 6 headline): per-org ideological development as the 28th engine system, owner-ratified 6-ruling slate executed shadow-first (Units 1-4 + 7a live canvas); recording ADR — org doctrine attrs are domain… |  |
| [ADR072](ADR072_divergence_channel.yaml) | 2026-07-15 | proposed | The Divergence Channel (Option-C generalized): a shadow reading pairing an AUTHORED/subjective pole (off-graph, II.9/VIII.9) with a MATERIALLY-measured pole, surfacing their DIVERGENCE as the first-class signal. Owner ruling "design genera… |  |
| [ADR071](ADR071_program20_means_of_production.yaml) | 2026-07-15 | accepted | Program 20 (Means of Production): infra-as-code subrepo + AI modernization — deploy/ extracted via subtree split into a local-only babylon-infra mount, Nix flake devshell as system layer only (Article X.1 scoped to the production host), Cl… |  |
| [ADR070](ADR070_emergent_class_partition.yaml) | 2026-07-14 | accepted | Program 19 (Emergent Class Partition): per-node class position derived from the dialectic (PoleSample/PoleReading, OppositionRegistry.read_poles), SocialRole demoted to slots-as-positions seed vocabulary + display names; recording ADR unde… |  |
| [ADR069](ADR069_program18_c1_frontend_submodule.yaml) | 2026-07-14 | accepted | Program 18 (C1 — Frontend Submodule): src/frontend extracted to a public babylon-cockpit repo, consumed as a git submodule at src/frontend; web/ and src/babylon stay together; two-tier web-engine contract mechanism required as the seam saf… |  |
| [ADR068](ADR068_program17_wave1_sentinels.yaml) | 2026-07-14 | accepted | Program 17 Wave 1 (Light the Seam) + the Sentinels family (babylon.sentinels, 5 declared-invariant gates) + seam close-out: per-county Φ lit end-to-end (31,688 IMPORT_USE rows), events 14→34, endgame wired, 5 inspectors real, live verb cos… |  |
| [ADR067](ADR067_optimization_package.yaml) | 2026-07-11 | accepted | src/babylon/engine/optimization/ package: migrated the legacy tools sweep stack onto headless_runner, fixed the inert-defines crown bug, sanctioned a fast in-memory backend for tool-space |  |
| [ADR066](ADR066_program16_phase_v.yaml) | 2026-07-11 | accepted | Program 16 Phase V: waves 1-4 executed + live-verified; chrome layout single-source-of-truth (chrome/layout.ts) resolves recurring z-strata interception; branch pre-aligned to dev dependency wave (vite 8 / eslint 10 / prettier 3.9.5); open… |  |
| [ADR065](ADR065_program16_living_map.yaml) | 2026-07-11 | accepted | Program 16 (The Living Map): map-first game UI — TIGER county cartography with redrawable political claims, imperial-rent default lens, recursive InspectionStack over /explain formula provenance, MIM-voiced copy, narration scaffolding; res… |  |
| [ADR064](ADR064_program15_gauntlet.yaml) | 2026-07-11 | accepted | Program 15 (The Gauntlet): two-tier CI/CD — 4-min determinism-gated dev lane vs full main pipeline; security stack; hooks surgery; infra validation + ephemeral Hetzner; items 40+41 closed; tag-driven releases |  |
| [ADR063](ADR063_program14_correspondence.yaml) | 2026-07-11 | accepted | Program 14 (Correspondence): kernel/topology/domain/intelligence re-layering with import-linter law, repo-hygiene gate, six ratified fork deletions; subrepos rejected, Rust deferred to a measured trigger |  |
| [ADR062](ADR062_amendment_q_behavioral_contracts.yaml) | 2026-07-09 | accepted | Amendment Q (Constitution v2.9.0): Behavioral Contracts / Durable Spec — III.12 rewrite test + canonical hash serialization + float honesty + redundant verification; VIII.13 Spec Trapped in Implementation; program 13 registered (determinis… |  |
| [ADR061](ADR061_program12_cockpit.yaml) | 2026-07-09 | accepted | Program 12 — The Cockpit: clean-room frontend rebuild at src/frontend with a data-spine phase first (spec-109..112); wave-1 executed via parallel sonnet worktree lanes (A8/A1/A3+A5/A6/A2/A4/B1 merged; A7 scouted, awaiting owner design ruli… |  |
| [ADR060](ADR060_constitution_v2_8_0.yaml) | 2026-07-09 | accepted | Constitution v2.8.0: relocated to repo-root CONSTITUTION.md; Article VII de-particularized (aesthetics leave the constitution); II.6/II.10/III.7 factual+determinism drift fixed; III.11 Loud Failure added; Amendment C resolved (OODA = org-n… |  |
| [ADR059](ADR059_fork_reconciliation_ledger.yaml) | 2026-07-09 | accepted | Fork Reconciliation Ledger (Part 2 of the src/ sweep): rigor+data-accuracy recommendation per successor-fork (delete-orphan/wire-orphan/reconcile/unify), adversarially verified; ledger proposes, owner disposes, Part-2b implements |  |
| [ADR058](ADR058_src_simplification_sweep.yaml) | 2026-07-09 | accepted | src/ simplification sweep (Phases A–D): canonical player-editable defines.yaml single source of truth + decision-free dedup/deadcode/naming; not-quite-byte-identical items deferred to a Part-2 fork ledger | ADR059 |
| [ADR057](ADR057_spec_103_trade_surfaces.yaml) | 2026-07-05 | accepted | Spec 103: Trade surfaces — per-bloc lines, import-exposure provenance, trade panel |  |
| [ADR056](ADR056_spec102_gamma_hydration_and_shocks.yaml) | 2026-07-04 | accepted | Gamma hydration (alpha + gamma_import per year) + deterministic scheduled bloc shocks (spec-102): verified baseline-neutral (no re-baseline), determinism-hash session-id leak disclosed |  |
| [ADR055](ADR055_spec101_trade_activation.yaml) | 2026-07-04 | accepted | Trade activation + national-Φ attribution to blocs by trade share (spec-101): boundary flows live, injective node→bloc crosswalk, scope-renormalised exposure, relative conservation residual |  |
| [ADR054](ADR054_spec_071_reactionary_subject.yaml) | 2026-07-04 | accepted | The Reactionary Subject: FascistFactionSystem @17.4 + entitlement/chauvinism/volatility + carceral create-on-demand (spec-071) |  |
| [ADR053](ADR053_storage_scaling_program.yaml) | 2026-07-03 | accepted | Storage scaling program: compose PG16 + partitioning + local Parquet archival + delta persistence + tick_commit hash chain (specs 087-089) |  |
| [ADR052](ADR052_rustworkx_graph_substrate.yaml) | 2026-07-03 | accepted | rustworkx graph substrate: BabylonGraph with insertion-ordered mirrors (Amendment L) |  |
| [ADR051](ADR051_lawverian_dialectics_refactor.yaml) | 2026-07-03 | accepted | Lawverian dialectics: opposition registry + adjunction instances + level lattices + fixed-point regimes (project/06 A-E) |  |
| [ADR050](ADR050_qcew_suppression_imputation.yaml) | 2026-07-02 | accepted | Spec 086: QCEW loader reimplementation with synthetic suppression imputation |  |
| [ADR049](ADR049_election_lab_catalog_addition.yaml) | 2026-05-18 | accepted | Data-catalog PATCH — add MIT Election Lab county-presidential dataset (ratified 2026-07-22 as v2.7.2 MIT_Election_Lab, P25 U6/ADR132) |  |
| [ADR048](ADR048_spec_070_balkanization.yaml) | 2026-05-18 | accepted | Sovereign Topology + Faction Influence + Balkanization (spec-070) |  |
| [ADR047](ADR047_sqlite_per_tick_read_cache.yaml) | 2026-05-17 | accepted | Spec 069: Per-bridge SQLite reference-data cache to remove DB I/O from the per-tick path |  |
| [ADR046](ADR046_bea_io_ingest.yaml) | 2026-05-17 | accepted | Spec 068: BEA national I-O ingest with BEAShareLookupService as the II.11 cross-subsystem contract |  |
| [ADR045](ADR045_qcew_normalization.yaml) | 2026-05-16 | accepted | Spec 067: Normalize fact_qcew_annual — DELETE BLS rollups, downstream consumers SUM the leaves |  |
| [ADR044](ADR044_engine_integration_into_bridged_runner.yaml) | 2026-05-16 | accepted | Spec 066: Wire SimulationEngine.run_tick through the headless bridged runner |  |
| [ADR043](ADR043_ideology_baseline_placeholder.yaml) | 2026-05-16 | accepted | Spec 066: Explicit ideology baseline placeholder (r=0.05, l=0.50, f=0.45) |  |
| [ADR042](ADR042_spec_065_engine_bridging.yaml) | 2026-05-15 | accepted | Spec 065: Engine-bridging — real per-tick state behind the headless runner |  |
| [ADR041](ADR041_spec_064_headless_simulation_runner.yaml) | 2026-05-14 | accepted | Spec 064: Headless Postgres-backed simulation runner as canonical CLI |  |
| [ADR040](ADR040_spec_062_cross_scale_integration.yaml) | 2026-05-12 | accepted | Spec 062: Cross-Scale Integration — value, substrate, and tick propagation |  |
| [ADR039](ADR039_spec_061_real_backend_wireup.yaml) | 2026-05-12 | accepted | Spec 061: Real Backend Wire-Up — cutover, model pin, hybrid retry, custom DRF handler |  |
| [ADR038](ADR038_invariant_test_bundle.yaml) | 2026-05-11 | accepted | Spec 060: Invariant test bundle — property/metamorphic cross-domain invariants |  |
| [ADR037](ADR037_test_skip_remediation.yaml) | 2026-05-10 | accepted | Spec 059 follow-up: Test-skip remediation audit (76 skips classified by reason) |  |
| [ADR036](ADR036_orphan_schema_audit.yaml) | 2026-05-10 | accepted | Spec 059: Orphan JSON schema audit — per-schema disposition (US6 / FR-015 / SC-008) |  |
| [ADR035](ADR035_leontief_imperial_rent_pipeline.yaml) | 2026-05-09 | accepted | Spec 057: Leontief production-chain imperial rent replaces per-worker TVT calculator |  |
| [ADR034](ADR034_deferred_rag_architecture.yaml) | 2026-01-30 | accepted | Deferred RAG Architecture (ChromaDB When Needed) |  |
| [ADR033](ADR033_deterministic_simulation.yaml) | 2026-01-30 | accepted | Deterministic Simulation over Cryptographic Auditability |  |
| [ADR032](ADR032_networkx_hydration_pattern.yaml) | 2026-01-30 | accepted | NetworkX Hydration Pattern (Persist to SQLite, Compute in Memory) |  |
| [ADR031](ADR031_tick_keyed_temporal_tables.yaml) | 2026-01-30 | accepted | Tick-Keyed Temporal Tables for State History |  |
| [ADR030](ADR030_unified_sqlite_runtime.yaml) | 2026-01-30 | accepted | Unified SQLite Runtime Architecture |  |
| [ADR029](ADR029_hybrid_graph_architecture.yaml) | 2025-12-26 | accepted | Hybrid Graph Architecture: NetworkX (Tactical) + KuzuDB (Strategic) |  |
| [ADR028](ADR028_code_complexity_gating.yaml) | 2025-12-26 | accepted | Cyclomatic Complexity Gating for AI-Heavy Development |  |
| [ADR027](ADR027_frontend_stack.yaml) | 2025-12-14 | accepted | NiceGUI (Native Mode) with Tailwind CSS |  |
| [ADR026](ADR026_nicegui_root_function_pattern.yaml) | 2025-12-14 | accepted | NiceGUI Root Function Pattern (No @ui.page decorator) |  |
| [ADR020](ADR020_parameter_tuning_methodology.yaml) | 2025-12-11 | accepted | Sensitivity Analysis for GameDefines Tuning |  |
| [ADR019](ADR019_exception_hierarchy.yaml) | 2025-12-09 | accepted | Unified exception hierarchy (33 → 10 classes) |  |
| [ADR018](ADR018_logging_strategy.yaml) | 2025-12-09 | accepted | Python stdlib logging with custom enhancements |  |
| [ADR017](ADR017_fractal_topology.yaml) | 2025-12-09 | proposed | Fractal Topology for Internal Colonies |  |
| [ADR016](ADR016_fascist_bifurcation.yaml) | 2025-12-09 | accepted | The Fascist Bifurcation: Solidarity as Infrastructure |  |
| [ADR015](ADR015_llm_provider_abstraction.yaml) | 2025-12-08 | accepted | LLM Provider Protocol with DeepSeek as Primary |  |
| [ADR014](ADR014_vertical_slice_scope.yaml) | 2025-12-08 | accepted | Vertical Slice Scope for Phase 3 Completion |  |
| [ADR013](ADR013_system_protocol.yaml) | 2025-12-08 | accepted | System Protocol for Modular Engine Architecture |  |
| [ADR012](ADR012_service_container.yaml) | 2025-12-08 | accepted | ServiceContainer for Dependency Injection |  |
| [ADR011](ADR011_pure_graph_architecture.yaml) | 2024-12-07 | accepted | Pure Graph Architecture: Graph + Math = History |  |
| [ADR010](ADR010_direct_formula_architecture.yaml) | 2024-12-07 | accepted | Direct Entities + Formulas architecture (bypass Economy/Politics classes) |  |
| [ADR009](ADR009_networkx_topology.yaml) | 2024-12-07 | accepted | NetworkX for Topology layer graph storage |  |
| [ADR008](ADR008_test_separation.yaml) | 2024-12 | accepted | Separate fast tests from AI tests |  |
| [ADR007](ADR007_data_driven_design.yaml) | 2024-12 | accepted | Game logic in data, not code |  |
| [ADR006](ADR006_pydantic_models.yaml) | 2024-12 | accepted | Pydantic for all game objects |  |
| [ADR005](ADR005_json_schema_2020.yaml) | 2024-12-07 | accepted | JSON Schema Draft 2020-12 |  |
| [ADR004](ADR004_json_over_xml.yaml) | 2024-12-07 | accepted | JSON for game data instead of XML |  |
| [ADR003](ADR003_ai_as_observer.yaml) | 2024-12 | accepted | AI generates narrative, never controls mechanics |  |
| [ADR002](ADR002_sqlite_over_postgres.yaml) | 2024-12-07 | accepted | SQLite instead of PostgreSQL |  |
| [ADR001](ADR001_embedded_trinity.yaml) | 2024-12 | accepted | Three-layer local architecture (Ledger/Topology/Archive) |  |

<!-- END GENERATED ADR TABLE -->
