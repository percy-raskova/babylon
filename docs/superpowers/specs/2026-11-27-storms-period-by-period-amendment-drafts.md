# Signed by the Director on 28 November 2026 within Amendment AN (v4.5.0)

Recorded in ADR329. The text below is the draft as signed, through the combined draft of the same
day, `docs/superpowers/specs/2026-11-27-dice-for-actors-and-storms-amendment-drafts.md`, which
carries this storm wording word for word. That draft also changes one sentence of decision 14
below, "V1 has no tensor or parallel-independence declaration", for actors' choices. The optional
sentence for ADR224 in section 2 is not part of the signed text.

**What the drafts permit, and nothing more.** On 27 November the Director picked "Period by period"
for storms ("Each period draws its own weather inside the simulation. The player sees no difference.
It needs three of your decisions changed, and a branch of the timeline may meet different weather.")
and "Answer to the world" ("A storm's chance in a place may depend on that period's world: the
season, a warming climate, defenses built or neglected. Every branch of one campaign still draws
from the same seed."). The drafts below permit one thing: a draw from the campaign's seed inside a
period, for storms only, whose chance may answer to the world, whose outcomes may only destroy or
burden, with replay still exact.

**How these texts change.** Article VIII: "A new or redefined mathematical primitive, a relaxed
constitutional prohibition, or a change to the reserved theoretical line needs a constitutional
amendment" (`CONSTITUTION.md`, lines 275 to 277). "An amendment must state the problem, the changed
law, affected commitments, transition treatment, verification, and version change. Historical
records remain immutable. Later decisions supersede them explicitly. They do not rewrite what an
earlier decision said." (lines 283 to 286). So:

- Amendment AJ's sentence is changed by a new constitutional amendment, which edits the
  Constitution's text as Amendment AM did. Its letter and the version it moves to are the
  Director's to assign; "Amendment AL and v4.3.0 name a change that ADR289 repealed, and they are
  not reused" (lines 449 to 450).
- ADR224 and ADR248 keep their bytes. A new recording ADR supersedes the named sentences only, as
  ADR224 itself superseded "ADR222 decision 6 only". "Would read" below is the law in force after
  that supersession, not an edit of the old file.

Note on location: the Constitution is `CONSTITUTION.md` at the repository root, not under `ai/` or
`docs/`.

**How an AJ draw works today, which the lead's reading relies on.** The ticket is drawn from a key
that "binds replay session, seed, tick, rule, sample, append-only slot, stable subject, and ordered
active elements" (`CONSTITUTION.md`, lines 345 to 348). The masses, which may read state, set only
the ticket intervals: "Allocation uses no binary64 arithmetic and consumes no randomness"
(`docs/reference/determinism-contract.rst`, line 51); "Adding or removing an unrelated rule or
carrier cannot change another instance's key, draw, selected outcome, or receipt" (lines 76 to 78).
So under AJ the world moves the chance and the key fixes the draw. THE LEAD'S READING (not the
Director's words) is that storms work this way. Whether two branches of one campaign share a replay
session is not stated (see "Other law", onboarding R1 and C4).

## 1. Amendment AJ (Constitution)

**Where.** `CONSTITUTION.md`, "Amendment AJ — Finite Material Transition Kernels", lines 308 to
358.

**Does it forbid the draw? Yes.** The decisive sentence is at lines 352 to 354.

Now reads (lines 352 to 358):

> AJ grants no stochastic authority to `Recognizer`, `ExternalEvent`, or `Intent`. It adds no
> universal sigmoid, empirical-distribution sampler, alternate RNG, arbitrary event forecast, or
> authored terminal branch. The kernel RNG remains a private realization seam. Exact language,
> ticket, projection, receipt, persistence, and migration rules live in
> `ai/decisions/ADR248_finite_material_transition_kernels.yaml` and the governed BSL and determinism
> references.

Would read:

> AJ grants no stochastic authority to `Recognizer` or `Intent`. It grants `ExternalEvent` one, for
> natural hazards only. An `ExternalEvent` of a declared natural-hazard kind may realize one finite
> kernel in a period, through the governed replay key, the one ticket draw and the choice receipt
> that every finite-kernel choice uses. Its masses may read that period's material state. Its
> branches carry only destroying or burdening effects that governed allowance rows name, or no
> effect. Every other `ExternalEvent` remains deterministic. AJ adds no universal sigmoid,
> empirical-distribution sampler, alternate RNG, arbitrary event forecast, or authored terminal
> branch. The kernel RNG remains a private realization seam. Exact language, ticket, projection,
> receipt, persistence, and migration rules live in
> `ai/decisions/ADR248_finite_material_transition_kernels.yaml` and the governed BSL and determinism
> references.

Why this is the smallest: one sentence is split; the list of things AJ adds no stays word for word;
the key, ticket and receipt rules of Article V (lines 188 to 192) and of AJ (lines 345 to 350) are
untouched, so replay stays exact. "Its masses may read that period's material state" admits the
season, a warming climate and defenses, and excludes what any organization knows.

**Sentences of AJ that need no change.**

- Lines 333 to 335: "Events remain deterministic observations. A recognizer can observe a
  post-transition state but cannot draw randomness. An event declaration owns no probability." The
  chance belongs to the rule's kernel; the storm's record is still an observation. No change.
- Lines 319 to 322: "A shared cause requires one joint kernel over its whole governed carrier.
  Babylon does not infer independence between separately authored quantities". Kept on purpose: a
  storm over several places is one cause and one kernel.
- Lines 323 to 325: "A write to another node, an edge, a hyperedge, or graph shape requires a joint
  carrier kernel and is not exactly enumerable in v1." No wording change proposed; whether a storm's
  writes across a place's workplaces and routes are legal in v1 without a projection is not stated
  (see ADR248 below).

## 2. ADR224 (the rule roles)

**Where.** `ai/decisions/ADR224_bsl_causal_composition_contract.yaml`.

**Does it forbid the draw? No, not as such.** ADR224 says nothing about chance. It forbids every
shock, drawn or dated, until rows exist, and it closes the road of dressing a shock as a Mechanic to
borrow the Mechanic's draw. The texts:

- Lines 64 to 67 (decision 3): "Mechanic retains the ordinary typed BSL effect algebra because an
  endogenous mechanic must be able to derive outcomes. Recognizer, ExternalEvent, and Intent are
  exact-allowlist and default-deny."
- Lines 81 to 88 (decision 4): "ExternalEvent and Intent have no allowance rows. ... Executable
  shocks and action intents remain impossible until a later governed decision adds exact pressure,
  capacity, burden, or next-week-intent rows."
- Lines 152 to 154 (decision 10): "It does not add Gate 4 shocks or Gate 5 player actions. Those
  gates must extend the empty restricted-role allowance tables through their own named mechanics
  and verification."
- Lines 158 to 160 (consequences): "A governed production shock or action cannot regain mechanic
  authority by relabeling itself: its declaration must match the independent production manifest".

These bound the draft of 26 November (storms drawn once) exactly as much as the pick. What the pick
needs from ADR224 is what ADR224 itself foresees: "a later governed decision" that adds the burden
rows (the seven of the design's E19). The relabel rule should stay: the storm gets its draw as an
`ExternalEvent` under the amended AJ, not as a Mechanic.

**Smallest change of wording: none required.** If the Director wants ADR224 to say in words that the
walk covers a hazard's branches, one optional sentence:

Now reads (lines 66 to 70, decision 3):

> Recognizer, ExternalEvent, and Intent are exact-allowlist and default-deny. The loader walks the
> complete nested effect tree, including untaken guards and loop bodies.

Would read (optional):

> Recognizer, ExternalEvent, and Intent are exact-allowlist and default-deny. The loader walks the
> complete nested effect tree, including untaken guards and loop bodies, and every branch of a
> natural-hazard ExternalEvent's one finite kernel.

## 3. ADR248 (the record of Amendment AJ)

**Where.** `ai/decisions/ADR248_finite_material_transition_kernels.yaml`.

**Does it forbid the draw? Yes,** in decision 14, and decision 3 grants the draw to Mechanic rules
only.

**Decision 14.** Now reads (lines 153 to 158):

> 14. NO IMPLIED INDEPENDENCE OR NEW STOCHASTIC ROLE. One shared cause uses one joint kernel over
> its complete carrier. V1 has no tensor or parallel-independence declaration. Recognizer,
> ExternalEvent, and Intent remain deterministic. No universal sigmoid, empirical sampler, alternate
> RNG, stochastic recognizer, stochastic shock, stochastic intent, or authored terminal route is
> authorized.

Would read:

> 14. NO IMPLIED INDEPENDENCE OR NEW STOCHASTIC ROLE, BUT ONE FOR NATURAL HAZARDS. One shared cause
> uses one joint kernel over its complete carrier. V1 has no tensor or parallel-independence
> declaration. Recognizer and Intent remain deterministic. ExternalEvent remains deterministic,
> except that an ExternalEvent of a declared natural-hazard kind may hold one kernel under decisions
> 2 to 5 and 9: its masses may read material state, and its branches carry only governed destroying
> or burdening rows (ADR224 decision 4) or no effect. No universal sigmoid, empirical sampler,
> alternate RNG, stochastic recognizer, stochastic intent, authored terminal route, or other
> stochastic shock is authorized.

**Decision 3, first sentence.** Now reads (lines 54 to 55):

> One Mechanic rule may contain one direct, nonnested choose effect.

Would read:

> One Mechanic rule, or one natural-hazard ExternalEvent rule under decision 14, may contain one
> direct, nonnested choose effect.

Why this is the smallest: decisions 2 (exact Mass), 4 (ticket measure), 5 (realization identity,
private RNG) and 9 (choice evidence) apply to the storm unchanged, so replay is exact and receipted;
"One shared cause uses one joint kernel" stays, so no draw asserts independence between places; the
rest of decision 3 (branches may not emit or nest a choice; carrier-local writes under a projection)
stays. A storm needs no projection, because the game offers no forecast of the weather.

**Not settled by these words.** Decision 3 says "Cross-node, edge, hyperedge, and graph-shape
writes require a joint carrier kernel and refuse V1 enumeration" (lines 62 to 63). Whether a kernel
with no projection may write the burdens of a place's many workplaces and routes in v1 is not
stated. Branch bodies "may contain existing bounded deterministic Mechanic effects but no emit or
choose" (lines 58 to 60), so the storm's news must come from a deterministic rule beside it.

## Other law this touches

Each line: path and line, then whether it needs a change.

**The Constitution (`CONSTITUTION.md`).**

- Lines 75 to 79 (Article III): "No shock, scenario, coefficient, or hidden branch can guarantee a
  victory, collapse, political alignment, historical path, or terminal pattern." No change; a storm
  that only burdens guarantees none.
- Lines 81 to 84 and 403 to 428 (Amendment AM, no imposed functional form): needs the Director's
  reading, not new words. How a storm's chance moves with a defense or a warming climate must not be
  "a constant placed to set where or how steeply a response turns" (lines 404 to 405); AM's list of
  Designed quantities that are not response shapes (lines 405 to 407) does not name a hazard's
  chance.
- Lines 86 to 92 (Article III, acts): "All material effects become next-period intents". Cite; it
  governs acts, and whether a storm drawn in period N burdens N or N+1 is not stated.
- Lines 94 to 98 (Article III): "External events can introduce only their declared exogenous burden,
  capacity change, or pressure." No change; the drafts keep storms to destroying and burdening.
- Lines 100 to 102 (Article III): "an outcome that cannot respond to counterfactual play is a design
  defect." No change; cite for the branches.
- Lines 131 to 136 (Article V): "The engine must produce the same ordered events, state, and world
  hash from the same canonical input. That input includes ... random seed." No change; a seeded draw
  inside a period meets it.
- Lines 142 to 149 (Article V): "BSL supplies governed rules, shocks, policies, and action semantics
  as content." No change.
- Lines 173 to 179 (Article V, AJ restated): "No declaration of parallel independence exists." No
  change; binds the storm draw to one kernel per shared cause.
- Lines 188 to 192 (Article V): "Every finite-kernel choice must use the governed replay key, consume
  one exact integer ticket draw, and publish a hash-bound transactional choice receipt." No change;
  it is what keeps the storm draw exact.
- Lines 275 to 286 (Article VIII): the vehicle for the change, quoted at the head of this file.
- Lines 345 to 350 (AJ): the realization key binds "replay session". No change; whether a fork keeps
  its parent's replay session is not stated, and the lead's reading depends on it.
- Lines 368 to 370 (Amendment AK): "Content must state capacities, labor schedules, delays,
  retention, and any rate conversion in the declared period units." No change; a yearly hazard rate
  is stated per period.

**Decisions (`ai/decisions/`).**

- `ADR314_how_the_economy_adjusts.yaml`, lines 163 to 165 (A22 as recorded): "outside events from
  the world's state, a calendar or the campaign's seed". No change needed in the ADR's words. But
  the approved design it records, `docs/superpowers/specs/2026-11-21-how-the-economy-adjusts-design.md`,
  lines 323 to 325, says "drawn once from the campaign's seed, so that the same seed replays the same
  history". That conflicts in words with "Period by period". Pick 2 names three decisions, not A22.
  Whether A22's design text needs a change too is the Director's to say.
- `ADR314_how_the_economy_adjusts.yaml`, lines 42 to 44: the Director's words of 21 November,
  "shocks drawn from the campaign's seed". No change; consistent with the pick.
- `ADR250_economy_first_gate_order.yaml`, lines 47 to 53: the benchmark's "shocks entering only as
  governed external-event rows adding allowed pressure, burden, or capacity effects". No change; the
  calendar stays for the benchmark (pick 1).
- `ADR106_determinism_boundary.yaml`, lines 75 to 80: "Any randomness the engine actually consumes
  stays seeded exclusively through `SimulationConfig.rng_seed` (Constitution III.7); introducing an
  econophysics-derived distribution as a live sampling source (e.g. drawing per-tick noise from a
  Boltzmann/exponential fit) requires a constitutional amendment, not a citation." Names the retired
  Python configuration. No change; the storm draw is seeded, and its rates are Observed hazard rates,
  not an econophysics fit. Cite it.
- `ADR176_director_rulings_batch_gds_dispositions.yaml`, lines 90 to 91: "(20) The per-identity
  counter-based RNG rider is AUTHORIZED". No change; cite for draws keyed per identity.
- `ADR240_replay_action_tick_content_identity.yaml`, lines 35 to 37 and 52 to 55: "Campaign identity
  belongs to durability and player history. Replay session identity belongs to deterministic
  adjudication." and "campaign identity does not enter the material replay-tick preimage". No
  change; cite, because whether branches of one campaign share a replay session decides whether "the
  same seed" gives the same draws.
- `ADR226_t3_synthetic_emergence_evidence_boundary.yaml`, lines 60 to 64: the evidence audit "rejects
  time, calendar, RNG, forbidden intrinsic, ... authored schedule" fixtures in its bounded corpus. No
  change expected; the plan should check that storm draws stay outside that evidence corpus or are
  admitted there by name.
- `ADR257_four_week_simulation_interval.yaml`: records Amendment AK. No change.

**Standards and references.**

- `ai/bsl-architecture-standard.md`, line 935 (S-23): "Fog is epistemic and stays out of the tick
  hash." No change; the chance reads material state only.
- `ai/bsl-architecture-standard.md`, lines 134 to 136 ("one direct `choose` per Mechanic rule") and
  162 ("A shared cause uses one joint kernel"): restatements. The first needs updating after
  signature; the second stays.
- `docs/reference/bsl-language.rst`, lines 264 to 266 ("The finite kernel grants no stochastic
  authority to ``recognizer``, ``external-event``, or ``intent``.") and lines 352 to 355 ("BSL has no
  stochastic recognizer, stochastic event, ..."): restatements. Need updating after signature.
- `docs/concepts/event-system.rst`, lines 45 to 46 ("Under Amendment AJ, only this role can contain a
  finite material transition kernel.") and lines 53 to 56 (`ExternalEvent` "Remains deterministic ...
  It cannot draw a kernel"): restatements. Need updating after signature.
- `docs/reference/determinism-contract.rst`, lines 51 to 78: allocation and draw. No change; cited
  above for the lead's reading.
- `AGENTS.md`, line 61: "Executable shocks remain absent." The agents' compact. Needs updating when
  any shock lands, drawn once or period by period.

**The Game Design Standard** (`docs/superpowers/specs/2026-07-29-game-design-standard-design.md`).

- Line 113: "The sandbox is the game — one seeded, deterministic history; nothing scripted." No
  change; a seeded draw inside a period keeps one seeded history per seed and actions.
- Line 204: "same seed + same actions = same history". No change; consistent with the lead's
  reading.
- Line 181: "Narration never enters the tick hash". No change.

**Gameplay (`docs/gameplay/`).**

- `2026-10-25-porch-01.md`, line 77: "Outcomes are never previewed." and line 110: "Failure mode:
  spreadsheet popups. Visible math. Gameable multipliers." No change; the chance is never shown.
- `2026-10-25-porch-02.md`, lines 395 to 399: the seed "deterministically perturbs initial
  conditions". No change; it rules the opening only.
- `2026-10-26-onboarding-and-product-layer-design.md`, lines 321 to 325 (R5): "Per the
  Constitutional compact ("executable shocks remain absent")" and "zero scripted shock schedules".
  The design's E22 already sets the premise aside for nature; once signed, R5's premise is no longer
  true. Needs a note, not new law.
- Same file, lines 295 to 303 (R1) and 106 to 109 (C4): a fork "deterministically replays the
  committed journal" and "starts a new branch lineage with its own `branch_id`". Neither says
  whether the fork keeps the replay session. Needs a statement before the lead's reading can be
  relied on.
- `2026-10-26-peacetime-economic-verbs-design.md`, lines 247 to 249 and 579 (skimming is "never a
  random dice roll", "never a random roll") and `2026-10-26-combat-design.md`, lines 319 to 321
  (offers "never from an independent random table"). No change; they keep chance out of people's
  acts, and the drafts give chance to natural hazards only.
