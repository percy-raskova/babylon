# Signed by the Director on 28 November 2026 as Amendment AN (v4.5.0)

Recorded in ADR329. The text below is the draft as signed.

**What the drafts permit, and nothing more.** On 27 November the Director ruled twice. For storms
they picked "Period by period" and "Answer to the world" (quoted in full in
`docs/superpowers/specs/2026-11-27-storms-period-by-period-amendment-drafts.md`, lines 3 to 10).
For actors they picked "Dice for actors (Recommended)" (ADR328, D1 to D3). The drafts below permit
two things. First, as the storm draft has it: a draw from the campaign's seed inside a period, for
storms only, whose chance may answer to the world, whose outcomes may only destroy or burden, with
replay still exact. Second: for each single non-player actor, one draw a period among the acts the
game's rules open to it and that it can afford. The odds of that draw may be read from a recorded
answer of a pinned decision model. Without a recorded answer the actor takes the act its own
ranking puts first. Replay stays exact. The drafts permit no dice for what groups of households do,
no model asked inside a period, no model asked again in a replay, and no generated text in the input
path.

All line numbers are at commit `81d569253`. "Storm draft" means the file named above, whose
proposed wording for storms is kept here word for word.

## How these texts change

Article VIII: "A new or redefined mathematical primitive, a relaxed constitutional prohibition, or a
change to the reserved theoretical line needs a constitutional amendment" (`CONSTITUTION.md`, lines
275 to 277). "An amendment must state the problem, the changed law, affected commitments,
transition treatment, verification, and version change. Historical records remain immutable. Later
decisions supersede them explicitly. They do not rewrite what an earlier decision said." (lines 283
to 286). So:

- Amendment AJ and three sentences of Article V change by one new constitutional amendment, which
  edits the Constitution's text as Amendment AM did. Its letter and version are the Director's to
  assign (section 7). "Amendment AL and v4.3.0 name a change that ADR289 repealed, and they are not
  reused" (lines 449 to 450).
- ADR224, ADR248, ADR240 and ADR093 keep their bytes. One new recording ADR supersedes the named
  sentences only, as ADR224 superseded "ADR222 decision 6 only". "Would read" below is the law in
  force after that supersession, not an edit of the old file.
- The Game Design Standard's July text "remains an immutable decision record" and its v4 addendum
  "controls live product and delivery claims"
  (`docs/superpowers/specs/2026-07-29-game-design-standard-design.md`, lines 12 to 13). So its
  change is a new paragraph in the addendum (section 3).

## The form drafted for

The lead handed down this form. It is the lead's reading of the ruling, not the Director's words.

- An actor's choice is one finite kernel of a `Mechanic` rule, local to the actor's own node. It
  writes the act chosen for the next period on that node and nothing else. The `Intent` that
  carries the act out stays deterministic and reads what the kernel wrote.
- The branches are the declared acts of the actor's kind. An act not open or not affordable this
  period has mass 0 by the game's own rules.
- The masses of the open acts may be read from a recorded answer of a pinned decision model: asked
  between periods, outside adjudication, about what that actor may know under fog; stored with the
  period; never asked again in a replay. They become exact mass by `quantize-mass` and the existing
  ticket draw. There is no second source of randomness.
- With no recorded answer, the kernel is the Dirac case at the act the actor's own ranking puts
  first (ADR184).
- Actors' choice kernels in one period are declared independent given the closed state of the
  period before.
- The receipt carries the menu, the masses, the model's pin, the digest of what the model was shown,
  and the ticket.
- The model generates no text and adjudicates nothing.

**When an act happens.** The model reads the state as period N closed. The kernel draws inside
period N+1. The act it writes is carried out in N+2, because "All material effects become
next-period intents and enter only the next four-week causal interval" (`CONSTITUTION.md`, lines 89
to 90). A player's act chosen at the same turn is carried out in N+1. Section 7 asks whether this
one-period lag is accepted.

**How an AJ draw works today, which this form relies on.** The ticket is drawn from a key that
"binds replay session, seed, tick, rule, sample, append-only slot, stable subject, and ordered
active elements" (`CONSTITUTION.md`, lines 346 to 348). The masses set only the ticket intervals:
"Allocation uses no binary64 arithmetic and consumes no randomness"
(`docs/reference/determinism-contract.rst`, line 51). So a recorded answer moves the odds and never
the draw, and an actor's draw is fixed by the seed, the period, the rule and the actor.

## 1. Amendment AJ (Constitution)

**Where.** `CONSTITUTION.md`, the section headed "Amendment AJ" (Finite Material Transition
Kernels), lines 308 to 358.

**Does it forbid storms? Yes,** at lines 352 to 354, as the storm draft says.

**Does it forbid actors' dice? Yes, in one sentence; and it is silent where the form needs words.**
Taking the five points in turn:

- *Who may draw.* A `Mechanic` already may: "Under Amendment AJ, only this role can contain a finite
  material transition kernel" (`docs/concepts/event-system.rst`, lines 45 to 46). The form keeps the
  `Intent` deterministic, so "AJ grants no stochastic authority to ... `Intent`" (lines 352 to 353)
  needs no change for the dice. No change needed.
- *Where a mass may come from.* AJ says nothing. Its masses come from BSL expressions (ADR248
  decision 2). A recorded answer is not among the canonical inputs that Article V names: "That input
  includes the initial state, content, player and non-player intents, reference digests, and random
  seed" (lines 133 to 134). Words are needed, in AJ and in Article V.
- *Carrier-local writes.* AJ requires them only with a projection: "A kernel paired with a finite
  projection keeps all material writes carrier-local: it can update only its literal `self` node"
  (lines 322 to 324). The form asks for them always. Words are needed, and they tighten.
- *The independence declaration.* Forbidden as written: "Babylon does not infer independence between
  separately authored quantities, and v1 adds no tensor or parallel-independence declaration" (lines
  320 to 322). Without the declaration, thousands of actors who read one closed state would be read
  as "A shared cause [that] requires one joint kernel over its whole governed carrier" (lines 319 to
  320): one kernel whose outcomes are every combination of every actor's acts. That kernel is not
  finite in practice and is not what the Director ruled.
- *Replay keys and receipts.* The key needs no change (lines 345 to 350). The receipt needs three
  more facts. Words are needed.

Now reads (lines 317 to 325, the paragraph the declaration touches):

> A kernel distributes exact mass over a finite, typed enumeration of bounded material effect
> bundles. It cannot distribute over events, victory or defeat, terminal routes, historical
> outcomes, or a hidden downstream result. A shared cause requires one joint kernel over its whole
> governed carrier. Babylon does not infer independence between separately authored quantities, and
> v1 adds no tensor or parallel-independence declaration. A kernel paired with a finite projection
> keeps all material writes carrier-local: it can update only its literal `self` node. A write to
> another node, an edge, a hyperedge, or graph shape requires a joint carrier kernel and is not
> exactly enumerable in v1.

Now reads (lines 352 to 358, the paragraph the storms touch): quoted in the storm draft, lines 49 to
54.

Would read (lines 317 to 358 as one text; the storm paragraph is the storm draft's, word for word):

> A kernel distributes exact mass over a finite, typed enumeration of bounded material effect
> bundles. It cannot distribute over events, victory or defeat, terminal routes, historical
> outcomes, or a hidden downstream result. A shared cause requires one joint kernel over its whole
> governed carrier. Babylon does not infer independence between separately authored quantities, and
> v1 adds no tensor declaration. It adds one parallel-independence declaration, for the choices of
> actors stated below. A kernel paired with a finite projection keeps all material writes
> carrier-local: it can update only its literal `self` node. A write to another node, an edge, a
> hyperedge, or graph shape requires a joint carrier kernel and is not exactly enumerable in v1.
>
> [Lines 327 to 350 unchanged: `Mass`, `Probability`, `Intensity` and dialectical weight; events as
> deterministic observations; the realization key, transactions and receipts.]
>
> An actor's choice is one kernel of a `Mechanic` rule, local to the actor's own node. Its branches
> are the declared acts of the actor's kind. Its one write is the act chosen for the next period, on
> its literal `self` node, with or without a projection. The `Intent` that carries the act out
> remains deterministic and reads that write. An act that the rules do not open to the actor this
> period, or that it cannot afford, has mass zero. The masses of the open acts may be read from a
> recorded answer of a pinned decision model: a model that returns probabilities over a given list
> and generates no text. It is asked between periods about what that actor may know. Its answer, or
> the recorded absence of one, is stored with the period as canonical input. A replay reads the
> record and never asks again. The answer becomes exact mass only through the one governed
> conversion, and the ticket draw is the kernel's own. Where the period records no answer, the
> choice is the Dirac case at the open act that the actor's own ranking puts first. The choice
> kernels of different actors in one period are declared independent given the state as the
> previous period closed it: each reads that state and its own record, and none reads another's
> draw. A common reading of that state is a shared condition, not a shared cause. An actor's choice
> receipt also records the open acts, the source of the masses, the model's revision and weights
> digest, and the digest of what the model was shown. No other kernel takes a mass from a model.
>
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

**Why this is the smallest.**

- One clause of lines 321 to 322 changes ("or parallel-independence" moves into a declaration).
  "A shared cause requires one joint kernel" and "Babylon does not infer independence" stay, so the
  storm over several places is still one kernel, and the declaration is declared, not inferred.
  This is note 32's D4: "independence is a decision, not a default ... declaring the independence
  out loud and paying for it" (`docs/gameplay/research/32-lawvere-1962-probabilistic-mappings.md`,
  lines 474 to 481). The price, stated for the Director: a joint move by two actors in one period,
  such as two landlord companies acting in concert, cannot come from the dice. It can come only from
  one actor whose node holds both, or from the state one period earlier.
- One paragraph is added. It uses AJ's own Dirac case ("Existing deterministic mechanics embed as
  one-outcome Dirac kernels", lines 314 to 315) for the fallback. It adds no new kind.
- The storm paragraph is the storm draft's. Its list "no universal sigmoid, empirical-distribution
  sampler, alternate RNG" stays and still holds: the model samples nothing, and the one draw is the
  kernel's.
- "No other kernel takes a mass from a model" keeps storms, sparks and every other kernel on masses
  that rules compute.

**Sentences of AJ that need no change for the dice.**

- Lines 317 to 319: a finite, typed enumeration of material effect bundles. The act chosen for the
  next period is a next-period intent, and Article III makes it a material effect (lines 89 to 90).
- Lines 327 to 331: "No implicit coercion joins these kinds." A recorded answer is read as a number
  and converted explicitly.
- Lines 333 to 343: events stay deterministic observations of the post-transition state.
- Lines 345 to 350: the key and the transaction. Masses are not in the key.

**Article V sentences in the same amendment.** Article V restates AJ and lists the canonical input.

- Lines 131 to 134. Now reads: "The engine must produce the same ordered events, state, and world
  hash from the same canonical input. That input includes the initial state, content, player and
  non-player intents, reference digests, and random seed." Would read: "The engine must produce the
  same ordered events, state, and world hash from the same canonical input. That input includes the
  initial state, content, player and non-player intents, recorded decision-model answers and their
  recorded absences, reference digests, and random seed."
- Line 179. Now reads: "No declaration of parallel independence exists." Would read: "One
  declaration of parallel independence exists: the choices of different actors in one period, given
  the state as the previous period closed it."
- Lines 157 to 160: section 2.
- No change needed: lines 147 to 149, "Database access, wall-clock time, narration, rendering, and
  network services must not take part in adjudication." The model process takes no part; only its
  record does, as input. Lines 188 to 192, "Every finite-kernel choice must use the governed replay
  key, consume one exact integer ticket draw, and publish a hash-bound transactional choice
  receipt." The actor's choice does exactly that. Lines 185 to 186, "Every materialized projection
  must be deterministic for the same committed state, knowledge, definitions, templates, and
  projection version." The sheet shown to the model is such a projection and is bound by it.
- No change needed: lines 138 to 140, "Required inputs that are absent or invalid must fail loudly.
  A subsystem must not silently skip its work, substitute a plausible default". This is why the
  drafts record an absent answer as absent, and refuse an invalid answer instead of falling back to
  the ranking (ADR248 decision 15 below).

## 2. The Constitution's sentence on what AI may do

**Where.** `CONSTITUTION.md`, Article V, lines 157 to 160.

Now reads:

> State is data, the engine is transformation, and clients are projections. AI can observe,
> retrieve knowledge allowed by fog, and narrate with citations. AI must not adjudicate mechanics or
> retrieve hidden ledger truth. A client can emit intent but must not mutate authoritative state
> directly.

**Does a recorded answer that feeds a kernel's masses "adjudicate mechanics"? Not in those words.**
Article V gives adjudication to the engine: "The Rust engine adjudicates one four-week tick ... as
a pure transformation over a working copy" (lines 142 to 143). Under the form the engine still
decides what is open and what it costs, converts the masses, draws, and carries the act out.

**But the text does not permit it either, so a sentence is needed.** The sentence grants three
things: observe, retrieve, narrate. Supplying a mass that shapes a material draw is none of them.
The recording of the v4 rewrite reads the clause as a closed grant: "The lean law keeps
observer-only, fog-safe AI; the exact homes preserve the no-LLM input path"
(`ai/decisions/ADR221_game_first_refoundation_v4.yaml`, line 118). Arguing that a decision model is
not "AI" or not an "LLM" would rest on a gap in words, and a reviewer could refuse it.

Would read:

> State is data, the engine is transformation, and clients are projections. AI can observe,
> retrieve knowledge allowed by fog, and narrate with citations. A pinned decision model can also
> supply, between periods, the odds of one non-player actor's choice among the acts the rules open
> to it, from what that actor may know, as Amendment AJ states. AI must not adjudicate mechanics or
> retrieve hidden ledger truth. A client can emit intent but must not mutate authoritative state
> directly.

**Why this is the smallest.** One sentence is added. "AI must not adjudicate mechanics" stays word
for word. "From what that actor may know" keeps the fog boundary: the model is shown the actor's own
books, which are allowed by that actor's fog; it is never shown what that actor may not know, and
never the player's hidden state. The agents' compact restates this clause ("AI can parse, retrieve,
and narrate. Only the engine judges mechanics.", `AGENTS.md`, line 37) and needs the same sentence
after signature.

## 3. The Game Design Standard, section 5

**Where.** `docs/superpowers/specs/2026-07-29-game-design-standard-design.md`, section 5, line 181.

Now reads (line 181):

> **Two voices, one truth.** The deterministic event stream *is* the history; the narrator is a
> voice
> over it, never a hand in it. Narration never enters the tick hash; the LLM never touches the input
> path (Amendment V); every narration is attributed and cached by (entity, tick, model_pin) —
> replays never re-roll the story.

**Does it forbid the seam? Yes.** "The LLM never touches the input path" is the decisive clause.
Its source is Amendment V, whose duty now lives in a record: "Amendment V: II.5 narrator-only (no
LLM
in the input path per ruling R4" (`ai/decisions/ADR093_amendments_v_w_x.yaml`, line 30); ADR221 says
the cited records "retain the no-input, observe-seam, and transport-neutral duties" (line 211).

**Why the change goes in the addendum, not in line 181.** The July text is an immutable record
(lines 12 to 13). And the addendum's conflict rule names only "Articles I, III, IV, VII, and VIII of
Constitution v4" as governing over the July text (lines 14 to 15). Article V is not among them, so
amending Article V alone would not displace line 181. A paragraph in the addendum, which "controls
live product and delivery claims" (line 12), does.

Would read (a new paragraph in the v4 governing addendum, before its end marker at line 103;
line 181 keeps its bytes):

> ### Decision models
>
> Section 5's narrator stays as written: a voice over the history, never a hand in it. Narration
> never enters the tick hash, the narrator's model never touches the input path, and replays never
> re-roll the story. One seam admits another model to the input path, and only this one. A pinned
> decision model, which generates no text, may supply the odds of a single non-player actor's choice
> among the acts the rules open to it, as Amendment AJ states. It is asked between periods about
> what that actor may know. Its answer, or the recorded absence of one, is stored with the period,
> enters the tick hash as an input, and is never asked again in a replay. Template-first holds here
> too: without the model the actor takes the act its own ranking puts first, so the game is whole
> with the model off, as it is with the narrator muted.

**Why this is the smallest.** The narrator's sentence is restated, not changed. The seam is named
once and closed by "only this one". The recording ADR supersedes ADR093's "no LLM in the input path"
for this seam only. The fallback sentence ties the seam to the Standard's own discipline,
"Template-first is the fallback and the discipline" (line 183), and to "Mute is always legal"
(`ai/decisions/ADR096_inference_lane_mechanics.yaml`, line 33).

**Alternative, if the Director prefers an edit in place.** Line 181 would read: "**Two voices, one
truth.** The deterministic event stream *is* the history; the narrator is a voice over it, never a
hand in it. Narration never enters the tick hash; the LLM never touches the input path (Amendment
V), except that a pinned decision model may supply the recorded odds of a single non-player actor's
choice (the v4 addendum); every narration is attributed and cached by (entity, tick, model_pin) —
replays never re-roll the story." This edits a record the addendum calls immutable, so it is not
recommended.

## 4. ADR248 (the record of Amendment AJ)

**Where.** `ai/decisions/ADR248_finite_material_transition_kernels.yaml`.

**Can `quantize-mass` take a recorded input today? Yes, as a number.** The evaluator accepts any
operand that evaluates to an integer or a binary64 value: "quantize-mass requires an Int or
Real-lane operand" (`rust/crates/babylon-bsl/src/evaluator.rs`, lines 684 to 698). `Probability`
values are in that lane ("The binary64 lane (§3.3): `Probability` / `Intensity` / `Coefficient` /
`Real`", same file, lines 68 to 69). Rounding "begins from the represented f64 value" (lines 687 to
688), so the record must hold the exact value the engine reads, fixed when it is recorded.

**Through which seat does a recorded value reach a rule? Not the intrinsic host.** That seat
dispatches pinned functions over values a rule has already computed
(`rust/crates/babylon-bsl/src/intrinsic_host.rs`, lines 85 to 104). Its one production host serves
`floor`, `exp`, `log` and
the exact sextet (lines 125 to 150). Its context carries only the engine's draw identity (lines 54
to 68). No intrinsic reads data. Values from outside a rule reach it today only as world state:
"Captured content, agency state and pending intents enter canonical world identity and checkpoint
restart" (`ai/decisions/ADR291_first_state_opponent_observation.yaml`, lines 48 to 49). The tick
runs over the graph, the rules, the session and the tick
(`rust/crates/babylon-tick/src/tick_runner.rs`, lines 1829 to 1837). So the lawful seat is an
engine-written field on the actor's
own node, admitted from the period's canonical input before any rule runs, that no rule may write.
The engine already keeps such a list, of node fields that no rule of any role may write
(`GOVERNED_WRITE_PROHIBITED_NODE_FIELDS`, `rust/crates/babylon-bsl/src/causal_contract.rs`, lines
665 to 680).

**Decision 2 (exact mass).** Now reads (lines 44 to 52):

> 2. EXACT MASS. BSL adds non-storable Mass with canonical m literals at nine-decimal precision and
> checked unsigned nanounit representation. Mass is legal only in literals, constants, bindings,
> checked addition and subtraction, branch masses, and the result of quantize-mass. It has no field,
> metric, write, event-payload, comparison, multiplication, division, fold, or implicit scalar
> conversion. quantize-mass is the only dynamic conversion from a numeric expression. It refuses
> negative, nonfinite, and overflowing input and rounds to nearest nanounit with ties to even.

Would read: the same, with one sentence added at the end:

> A recorded answer of a decision model reaches a kernel only as an engine-written numeric field of
> the actor's own node, and only through quantize-mass (decision 15).

**Decision 3 (finite kernel form).** Now reads (lines 54 to 55 and 60 to 63):

> One Mechanic rule may contain one direct, nonnested choose effect. [...] For a finite projection,
> the kernel Mechanic's branch and sibling material writes are carrier-local: only update-node
> against literal self is legal. Cross-node, edge, hyperedge, and graph-shape writes require a joint
> carrier kernel and refuse V1 enumeration.

Would read (the first sentence is the storm draft's, word for word; one sentence is added after the
carrier-local sentence):

> One Mechanic rule, or one natural-hazard ExternalEvent rule under decision 14, may contain one
> direct, nonnested choose effect. [...] For a finite projection, the kernel Mechanic's branch and
> sibling material writes are carrier-local: only update-node against literal self is legal. An
> actor's choice kernel (decision 15) is carrier-local in the same way with or without a projection.
> Cross-node, edge, hyperedge, and graph-shape writes require a joint carrier kernel and refuse V1
> enumeration.

**Decision 4 (ticket measure).** No change. Its refusals stand: "A zero total, arithmetic overflow,
or positive mass assigned zero tickets refuses" (lines 71 to 72). Decision 15 refuses an answer
with a zero total at admission, before any draw.

**Decision 5 (realization identity).** No change. "The choice instance binds replay session,
signed replay seed, tick, rule ID, sample QName, slot, stable subject, and ordered active elements"
(lines 76 to 78). The actor is the stable subject; the answer is not in the key. "An unrelated rule
or carrier cannot perturb another instance's result" (lines 80 to 81) is what makes the declared
independence true of the draws.

**Decision 9 (choice evidence).** Now reads (lines 106 to 111):

> 9. CHOICE EVIDENCE. ChoiceReceiptV1 remains distinct from identity-free AuditReceipt. It records
> encounter ordinal; rule, sample, and slot; stable carrier and ordered active elements;
> enum-ordered
> exact masses and ticket intervals; draw ticket; selected outcome; and allocation and instance
> digests. Both materially changing and no-change outcomes produce a receipt. Receipt observation
> cannot affect mechanics.

Would read: the same, with one sentence added before the last:

> An actor's choice receipt also records which acts were open, whether the masses came from a
> recorded answer or from the actor's ranking, the model's revision and weights digest, and the
> digest of the sheet the model was shown.

**Decision 10 (V2 durability).** Now reads (lines 113 to 115): "TickPayloadV2 adds ordered choice
receipts. CommittedTickEnvelopeV2 adds ChoiceReceipt as the sixth ordered family between Event and
Checkpoint." Would read: the decision as it stands, with one sentence added:

> The period's recorded decision-model answers and recorded absences are an ordered input family of
> the period, stored in the same envelope and bound by TickContentHashV1 beside the accepted-action
> batch.

**Decision 11 (one-way activation).** Now reads (lines 127 to 129): "The live reader and writer are
V2-only; no historical V1 decoder, alias, adapter, or fallback exists." Would read: the decision as
it stands, with one sentence added: "The receipt facts of decision 9 and the input family of
decision 10 activate one way, on the same terms."

**Decision 14.** Now reads (lines 153 to 158):

> 14. NO IMPLIED INDEPENDENCE OR NEW STOCHASTIC ROLE. One shared cause uses one joint kernel over
> its complete carrier. V1 has no tensor or parallel-independence declaration. Recognizer,
> ExternalEvent, and Intent remain deterministic. No universal sigmoid, empirical sampler, alternate
> RNG, stochastic recognizer, stochastic shock, stochastic intent, or authored terminal route is
> authorized.

Would read (the storm draft's text, word for word, except the one sentence both changes touch, "V1
has no tensor or parallel-independence declaration"):

> 14. NO IMPLIED INDEPENDENCE OR NEW STOCHASTIC ROLE, BUT ONE FOR NATURAL HAZARDS. One shared cause
> uses one joint kernel over its complete carrier. V1 has no tensor declaration; its one
> parallel-independence declaration is decision 15's, for actors' choices. Recognizer and Intent
> remain deterministic. ExternalEvent remains deterministic, except that an ExternalEvent of a
> declared natural-hazard kind may hold one kernel under decisions 2 to 5 and 9: its masses may read
> material state, and its branches carry only governed destroying or burdening rows (ADR224 decision
> 4) or no effect. No universal sigmoid, empirical sampler, alternate RNG, stochastic recognizer,
> stochastic intent, authored terminal route, or other stochastic shock is authorized.

**Decision 15 (new). Would read:**

> 15. ACTORS' CHOICES. An actor's choice is one kernel of a Mechanic rule, local to the actor's own
> node. Its branches are the declared acts of the actor's kind, in declaration order, and include
> one act of doing nothing that is always open. Its one write is the act chosen for the next period,
> by update-node on literal self. The Intent that carries the act out stays deterministic and reads
> that write. An act that the rules do not open this period, or that the actor cannot afford, has
> mass zero. The masses of the open acts come either from a recorded answer of a pinned decision
> model or, where the period records no answer for that actor, from the actor's ranking: all mass on
> the open act that ranks first by yield per unit spent toward its stated aim (ADR184), ties broken
> by enum order. A recorded answer is asked after the previous period closes, about the actor's
> sheet: what that actor may know, written by a fixed form for its kind. It is admitted before any
> rule runs, as engine-written numeric fields on the actor's own node that no rule may write. An
> answer that does not cover the open acts exactly, or gives them a zero total, refuses at
> admission; it never falls back to the ranking. In one period the choice kernels of different
> actors are independent given the state as the previous period closed it. The loader refuses a
> choice kernel whose masses or guards read a field that a rule of the same period writes before it,
> or that another choice kernel writes. No other kernel takes a mass from a decision model, and no
> modifier applies to a recorded answer.

**Why this is the smallest.** Decisions 4 and 5 stand, so the draw is the one ticket draw and the
key is the one key. Decision 2 gains a seat, not a second conversion. Decision 3 gains one sentence.
Decisions 9 to 11 gain the facts the form's receipt names. Decision 14 loses three words and gains a
pointer. Decision 15 holds the form in one place, so a reviewer reads one paragraph. The refusal at
admission obeys Article V's "must fail loudly" (lines 138 to 140). The loader check makes the
declared independence true by construction rather than by trust, in the manner of ADR224's
E-LOAD-058
(ADR224, lines 107 to 111).

**Decisions that need no change.** 1 (the kind; the chosen act is an effect bundle over a declared
enum), 6 (one typed analysis path), 7 and 8 (a projection of a choice kernel forecasts from its
masses like any other), 12 (observability), 13 (the spark pilot).

**Not settled by these words.** The sheet's form and the act enum of each kind are the plan's and
each kind's governed decision (section 5). Whether a branch of a campaign that diverges asks the
model anew or records absences is not stated; the storm draft's open point on whether a fork keeps
its replay session (its lines 279 to 282) bears on it too.

## 5. ADR224 (the rule roles)

**Where.** `ai/decisions/ADR224_bsl_causal_composition_contract.yaml`.

**Does a Mechanic rule that writes an actor's chosen act need a new allowance row as written? No.**
"Mechanic retains the ordinary typed BSL effect algebra because an endogenous mechanic must be able
to derive outcomes. Recognizer, ExternalEvent, and Intent are exact-allowlist and default-deny."
(lines 64 to 67). Allowance rows bind only restricted roles (decision 4, lines 74 to 88). A
production Mechanic needs only its attribution row: "every built-in production rule has one manifest
row" (lines 97 to 98).

**That is the gap.** As written nothing would hold a choice Mechanic to its one write. A rule that
draws dice and keeps the whole effect algebra could author outcomes by chance. It is the reverse of
the road ADR224 already closes: "A governed production shock or action cannot regain mechanic
authority by relabeling itself" (lines 158 to 159).

**Smallest change of wording: one sentence in decision 4.** Now reads (lines 81 to 85):

> ExternalEvent and Intent have no allowance rows. The production CI sentinel requires exact set
> equality between each non-Mechanic production rule's complete effect footprint and its
> `GOVERNED_EFFECT_ALLOWANCES` rows, and it requires unique allowance keys.

Would read:

> ExternalEvent and Intent have no allowance rows. The production CI sentinel requires exact set
> equality between each non-Mechanic production rule's complete effect footprint and its
> `GOVERNED_EFFECT_ALLOWANCES` rows, and it requires unique allowance keys. A Mechanic rule that
> holds an actor's choice kernel (ADR248 decision 15) is held to the same exact set equality against
> one actor-choice row, which names only the chosen-act field of its actor kind.

(The first sentence's "Intent have no allowance rows" is already overtaken at the commit by the rows
of ADR262, ADR291 and ADR301, `causal_contract.rs`, lines 572 to 602. The draft does not repair
that; it is a restatement for the plan to bring up to date.)

**The storm draft's optional sentence for decision 3** (its lines 116 to 125) is kept word for word
if the Director wants it.

**What "a later governed decision" must add for each kind of actor.** ADR224 says restricted
effects "remain impossible until a later governed decision adds exact ... next-week-intent rows"
(lines 86 to 88). For dice, each kind of actor needs one governed decision that adds:

1. The kind and its node: one decision-maker (a firm, an office, a local), never a household group
   (section 6).
2. Its stated aim, ruled by the Director (for public service bodies, ADR328 D7).
3. Its declared act enum, with the always-open act of doing nothing.
4. For each act, the rule that opens it and its cost, read from the closed prior state, each with
   its evidence class.
5. Its ranking for the fallback (ADR184), with no threshold.
6. Its sheet form: what it may know under fog, in the game's words. ADR291's bar applies:
   "Candidate evaluation cannot see hidden edges, actors, attributes or undisclosed player intents"
   (lines 31 to 32).
7. The engine-written answer fields on its node, added to the write-prohibited list.
8. The choice Mechanic's attribution row and its actor-choice row.
9. The Intent that carries the act out, with its next-week-intent row, reading the chosen act.
10. Its situations for the Director's panel (design rule A9).

Rules already ruled for a kind stand and take no dice. At the commit: the county administration's
list ("The county lists every household ... by the wage tax that household paid ... and pays down
the list until its money runs out", ADR301, lines 45 to 48); and firms' rules of 21 and 22 November
(design, section 2). The City PD's visit is "selected from the agency's own cases" (ADR291, lines
14 to 15),
with no rule of selection stated; whether it rolls is asked in section 7.

## 6. Amendment AM

**Where.** `CONSTITUTION.md`, lines 388 to 451. Not changed. ADR328 D2: "Amendment AM stands."

**The sentences that show the form does not touch it.**

- What AM forbids is a stipulated shape: "a response shape that a designer stipulates: a curve, or
  a constant placed to set where or how steeply a response turns" (lines 403 to 405). The form
  stipulates none. Its masses come from a record, its fallback from a ranking.
- AM's construct is about a population: "A rule decides for one member of a population by comparing
  material amounts that the causal circuit holds for that member ... The response of the population
  is the measure of its members that the rule admits." (lines 415 to 419). The form's dice are for
  one actor. What households do in answer still follows from this construct (ADR328 D2).
- The fallback is lawful under AM's own words: "A comparison of material amounts for one member is
  one of the algebraic operations from which a response can emerge. It is not an imposed form."
  (lines 429 to 431). A ranking by yield per unit spent compares amounts for one actor.
- The three prohibited forms (lines 422 to 426) are each absent: no constant where a response turns,
  no comparison or curve on "the mean or another bare summary of a population", no "parameter whose
  only role is the steepness, midpoint, or curvature of a response". Decision 15's "no modifier
  applies to a recorded answer" keeps the third one out of the odds.
- "Article IV and Amendment AJ are unchanged" (line 435) describes what AM did. It stays true of AM
  after the new amendment changes AJ, and AM keeps its bytes.

**The one way the form could drift into touching AM.** An "actor" whose node stands for many
members: a household group, a class, "the landlords of a county", or a particle (a particle is a
household group). Its odds would then be the share of a population that acts, set by a model. That
is a shape applied to "the mean or another bare summary of a population" (lines 423 to 425), and it
replaces AM's construct, where the response is "the measure of its members that the rule admits"
(lines 418 to 419). A reviewer refuses any actor kind whose node is not one decision-maker. If a
later design claims that a wave across many single actors emerges (a thousand landlord companies
evicting), AM's evidence rule binds that claim: "the rule for one member, the amounts that the rule
compares, and the population that the rule is measured over ... a mutation test in which removing
the dispersion changes the response" (lines 441 to 444).

## 7. What the Director assigns

The lead's recommendation on each, for the Director to take or change: 1 (a), one amendment, as
ADR328 D3 asks; 2 (a), v4.5.0; 3 (a), Designed, since the model and each aim are declared design
choices; 4 (a), the addendum paragraph; 5 (a), the lawful road, so an institution answers one
period later than the player can, to be judged in play; 6 (a), waiting is always an act. Item 7 is
asked without a recommendation in law: it turns on whether the Director counts ADR291's sentence
as a rule of selection. For play, the City PD is the first state actor a player meets, so dice
there would reach the screen first.

1. **The letter.** (a) One amendment, AN, carrying storms and actors' dice, as ADR328 D3 asks for
   one document. (b) Two: AN for storms, AO for actors' dice. AL is not reused (lines 449 to 450);
   AI names an unratified draft that ADR224 preserves (ADR224, lines 34 to 36, 128 to 130).
2. **The version.** (a) v4.5.0 for one amendment, a minor step as AJ's was ("Amendment AJ advances
   the Constitution to v4.1.0", ADR248, line 36). (b) v4.5.0 and v4.6.0 for two. (c) v5.0.0, if
   relaxing two prohibitions is taken as a major change. The header, footer, live pins and
   governance tests move with it, as AM's did (lines 445 to 446).
3. **The evidence class of an actor's choice rule whose masses come from a recorded answer.**
   Article IV allows four (lines 106 to 115). (a) Designed: the choice of model and of each aim is a
   design liberty, declared. (b) Calibrated: this needs "the target and method recorded" (line
   113), and the panel of rule A9 has no pass or fail, so it fits badly. (c) The rule's class
   follows its menu and costs, and the masses' source is carried only in the receipt. Article IV
   also says
   historical data "must not silently set a mechanic's response shape" (lines 126 to 127); a trained
   model's odds are declared and receipted, never silent, but the class should say what they are.
4. **Where the Standard's change lives.** (a) A paragraph in the v4 addendum (drafted). (b) An edit
   of line 181 in place (drafted as the alternative).
5. **The period of a non-player act.** (a) The model reads the close of N, the dice fall in N+1,
   the act is carried out in N+2: lawful as Article III stands. (b) Carried out in N+1, as a
   player's act is: this needs Article III's "All material effects become next-period intents"
   (lines 89 to 90) changed for non-player choices, which is not a small change.
6. **The act of doing nothing.** (a) Every kind's menu has one, always open, at no cost (drafted;
   it keeps a zero total from refusing a period). (b) None; an actor with no open act takes no
   choice that period, and decision 15's sentence on it is struck.
7. **The City PD.** ADR291's "selected from the agency's own cases" (lines 14 to 15). (a) A rule
   already ruled: it stands and takes no dice. (b) Not a ruled rule: the City PD rolls among its
   own cases, with ADR291's bounds unchanged.

## 8. What stays forbidden after signature

A reviewer can hold a later design against this list. Each line names the text that forbids it.

1. Dice for what groups of households do: who joins, pays, moves or rises (ADR328 D2; AM, lines 415
   to 426).
2. Dice for an actor whose node stands for many members: a household group, a class, a particle, or
   "the landlords of a county" (section 6).
3. A model asked inside a period, or any model process taking part in adjudication (Article V,
   lines 147 to 149).
4. A replay, restart or retry that asks the model again; an answer recomputed and presented as the
   original (AJ as amended; decision 15).
5. An absent answer left unrecorded, or an invalid answer silently replaced by the ranking (Article
   V, lines 138 to 140).
6. Generated text in the input path; narration in the tick hash; a narrator that reads a sheet or an
   answer beyond the player's fog (Standard, line 181; the addendum paragraph).
7. A mass from a model for anything but one non-player actor's choice: no storms, sparks,
   recognizers, events, shocks, prices or player acts by model ("No other kernel takes a mass from a
   model").
8. An act with positive mass that the rules did not open, or that the actor cannot afford (decision
   15).
9. A modifier on a recorded answer: a temperature, a sharpening, a floor, a threshold, a tilt, or a
   renormalization after the fact (AM, lines 425 to 426; note 32's D2, "conditions go in the domain
   or
   in the arrow; they never go on the output", lines 459 to 460).
10. A second source of chance, or a draw outside the kernel's ticket (AJ, lines 353 to 355; ADR248
    decision 5).
11. One actor's choice reading another actor's draw, or a field written earlier in the same period
    (decision 15's loader refusal).
12. Several actors asked together in one question (design rule A3), or a model that keeps memory
    between questions (design, section 4: "long memory lives in OBJECTS").
13. A sheet that shows an actor what it may not know: "hidden edges, actors, attributes or
    undisclosed player intents" (ADR291, lines 31 to 32; Article V, lines 157 to 160 as amended).
14. A choice Mechanic that writes anything but its chosen-act field (ADR224 decision 4 as amended).
15. A stochastic `Intent`; the act is carried out deterministically (AJ, lines 352 to 353, kept).
16. Dice for one side only, state actors but not organizations or the reverse: "Neither side gets a
    privileged mechanic" (`ai/decisions/ADR184_capacity_belongs_to_organizations.yaml`, line 61).
17. Dice where a rule is already ruled for that actor: the County Review's list (ADR301 R2); the
    firms' rules of 21 and 22 November; skimming, which "is never a random roll"
    (`docs/gameplay/2026-10-26-peacetime-economic-verbs-design.md`, lines 578 to 579).
18. A campaign that cannot be played without the weights (ADR096, line 33, "Mute is always legal";
    the addendum paragraph).
19. A remote service feeding a running game: the Metropole "observes-never-adjudicates"
    (`ai/decisions/ADR093_amendments_v_w_x.yaml`, lines 48 to 49).
20. Fed-trap offers drawn from "an independent random table"
    (`docs/gameplay/2026-10-26-combat-design.md`, lines 320 to 321). A menu built from the agency's
    own dossiers stays lawful.

## Other law this touches (actors' dice)

Each line: path and line, then whether it needs a change. The storm draft's list (its lines 174 to
286) stands for storms.

- `ai/decisions/ADR240_replay_action_tick_content_identity.yaml`, lines 39 to 43. Now reads: "The
  fixed outer preimage binds `ReplaySessionIdV1`, resolve tick, `ReplaySeed`, RNG V2, content and
  reference digests, prepared mechanics, stable prior and result worlds, the ordered accepted-action
  batch, and the exact tick payload." Needs a change in the recording ADR. Would read: "... the
  ordered accepted-action batch, the ordered recorded decision-model answers and recorded absences,
  and the exact tick payload."
- `ai/decisions/ADR093_amendments_v_w_x.yaml`, line 30, "no LLM in the input path per ruling R4".
  Superseded for the one seam only, by the recording ADR.
- `ai/decisions/ADR096_inference_lane_mechanics.yaml`, lines 46 to 50 (D4): the AI role has "SELECT
  on Hoist projection views + INSERT on narrator-prose and embedding tables ONLY". The process that
  asks the decision model reads actors' sheets and writes answers, which this role does not allow.
  Needs its own boundary decision with the plan; it gains no Ledger write either way.
- `ai/decisions/ADR184_capacity_belongs_to_organizations.yaml`, lines 58 to 60: both sides "rank
  what
  they could do by yield per unit spent and fund down the list until the money runs out". No change.
  The dice choose the act an actor funds first; the rest of its budget is funded down its own list,
  so the fallback is ADR184 exactly. Lines 145 to 152 (R10): an allocation "runs on BELIEF", so the
  sheet is the actor's dossier, not the truth.
- `ai/decisions/ADR182_derivation_inspector_rulings.yaml`, line 45: "STRUCTURE IS THE PREMISE;
  MAGNITUDES ARE EARNED." No change; the odds an actor faced are earned knowledge (design call 2).
- `CONSTITUTION.md`, lines 86 to 87 (Article III): "Player and non-player actors act through the
  same
  declared causal machinery. Actions must have an eligible actor, a target, and a cost or
  constraint." No change; the dice choose and the same Intent machinery acts.
- `docs/gameplay/2026-10-25-porch-01.md`, line 77: "Outcomes are never previewed." No change; the
  odds are not a preview shown by default.
- `AGENTS.md`, line 37 ("AI can parse, retrieve, and narrate.") and line 61. Restatements; need
  updating after signature.
- `docs/reference/bsl-language.rst`, lines 268 to 270 ("The language does not infer independence and
  has no tensor, parallel-choice, or independent-sample declaration.") and lines 260 to 263
  (carrier-local with a projection). Restatements; need updating after signature.
- `ai/bsl-architecture-standard.md`, lines 162 to 163 ("A shared cause uses one joint kernel; the
  language declares no implicit independence."). Stays true; a note on the declaration is owed.
- `docs/concepts/event-system.rst`, lines 58 to 60 (`Intent` "cannot draw a kernel"). No change.

## The amendment's own section (outline, for Article VIII, lines 283 to 284)

- **Problem.** Single non-player actors are predictable; the Director ruled dice for them, with odds
  from a pinned decision model, traced to the seed (ADR328 D1). Storms: as the storm draft has it.
- **Changed law.** Section 1's text of AJ; Article V, lines 133 to 134, 157 to 160 and 179.
- **Affected commitments.** Amendment AM unchanged (section 6); Article III unchanged; the
  Standard's
  addendum; ADR093, ADR224, ADR240 and ADR248 superseded in the named sentences only.
- **Transition.** No campaign format changes until the plan's activation; then one way, as ADR248
  decision 11 has it. Historical records keep their bytes.
- **Verification.** Same seed and same records give the same history; the model off gives a whole
  game on the ranking; removing the model changes odds, never what is possible; a recorded absence
  replays as the ranking; an invalid answer refuses at admission; reordering or adding an unrelated
  actor's choice changes no other draw; no choice kernel reads another's write.
- **Version.** Section 7.
