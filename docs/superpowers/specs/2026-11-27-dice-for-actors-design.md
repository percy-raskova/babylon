# Dice for actors: design

**Date:** 27 November 2026. **Status:** approved by the Director on 28 November 2026, "Approve as
written (Recommended)" (ADR329), with the Director's two answers of that day folded in (A5;
section 8, call 1). Its frame is ruled (ADR328, D1 and D2: "Dice for actors (Recommended)"). The
changes to the law are signed as Amendment AN (ADR329). Nothing here is built. It is the authority
the public agencies' design argues from, and the agencies are built after the pay fight's first
part.

**In one paragraph.** Each period, every non-player actor with more than one act open to it rolls
for what it does. The game's rules say which acts are open and what each costs. A pinned decision
model reads the actor's own situation, its stated aim and the contradictions it sits in, and gives
the odds of each act. The campaign's seed rolls. The act the dice pick is carried out by the engine
like any other. What households do in answer follows from their own conditions, as Amendment AM
says. Without the model the same actor takes the act its own ranking puts first, so the game is
whole without it.

**The Director's words (27 November).** "this is a game so its fine to have random and the ai model
can generate the dice roll probabilities ... this is how we model agents in the aggregate at scale:
by sending them game state to this and then like having a bunch of models roll based on the outcomes
and what not every turn. and if we can trace the random numbers to a seed generated every turn it
has randomness so entertainment, but also mathematical rigor. we already have a probability system,
i think we have the principled maths to do this, we can tie it into contradictions".

## 1. What the player sees

- Institutions and organizations stop being predictable. The landlord company whose buildings you
  struck may settle, or evict, or wait. The sheriff may raid your meeting or chase a grant. The same
  campaign replays the same way; a new campaign rolls differently.
- Every act an actor takes has a record: what it could have done, what it did. How much of the odds
  you see is earned, as other magnitudes are (ADR182).
- The people's answer is not rolled. Who joins, pays, moves or rises follows from what each
  household has, needs and risks.
- While you take your turn the world works out its odds. Ending the turn rolls them.

## 2. Goals, and what this is not

**Goals.** Surprise in what single actors do, traced to a seed and replayed exactly. One form for
every kind of actor. The game's own analysis decides what CAN happen; the model only weighs it. The
game is whole without the model.

**Not goals.** No dice for what groups of households do (ADR328, D2). No model inside the engine's
period. No generated text: narration stays the narrator's. No rule already ruled for an actor is
replaced: a firm still hires, prices and shuts by the rules of 21 and 22 November; the County Review
still ranks by wage tax paid.

**It would be a failure if** a replay asked the model again, if a campaign could not be played
without the weights, if an actor could take an act the rules had not opened or priced, or if the
model's reading of a class or a nation, and not the game's, decided what the masses do.

## 3. The rules

**A1. An actor's menu is the game's.** Each period the rules give each actor the acts open to it
that it can afford, each with its cost and what it is expected to bring by the actor's own aim. The
menu is a finite list declared for the actor's kind. An act that is not open or not affordable has
no chance.

**A2. An actor's sheet.** What the actor may know, and no more (fog): its own books, its file on
others, its stated aim, and the contradictions it is a party to, each with its two sides, which side
leads, and the material amounts on each. The sheet is written by a fixed form for its kind, in the
game's own words.

**A3. The odds.** A pinned decision model is asked one question about one sheet: which act. It
answers with a probability for each act of the menu. Each actor is asked alone and in the same form
every time, because what is asked together changes the answer (measured: by up to 10 points of
probability).

**A4. The roll.** The odds become exact mass by the one conversion Amendment AJ allows, and the draw
is the kernel's own: keyed by the campaign's seed, the period, the rule and the actor. No other
source of chance is added.

**A5. The act.** The act the roll picks becomes the actor's intent for the next period and is
carried out, paid for and receipted as any intent is. The receipt holds the menu, the odds, the
model's pin, the sheet's digest and the roll.

**Ruled 28 November: a period slower** ("A period slower (Recommended)"; ADR329). The model reads
the state as period N closed, the roll falls in N+1, and the act is carried out in N+2. After you
strike, there is one period in which the landlord, the sheriff or the school board has not
answered yet, and you can use it. It is judged in play and can be changed later.

**A6. Asked between periods, recorded, never asked again.** The model is asked after a period
closes, while the player takes their turn. Its answers are stored with the period. A replay reads
them. The engine's period stays a pure transformation of the state, the recorded inputs and the
seed.

**A7. Without the model, the ranking.** An actor's fallback is its own ranking: the open act that
brings most by its aim for what it costs, as ADR184 has it. This is the automaton the Director ruled
on 27 November, and it is the same kernel with all its mass on one act. A player without the
weights, the tests and the bench run on it, or on recorded odds.

**A8. Actors roll apart.** In one period every actor reads the same closed state and none sees
another's roll. Their rolls are independent given that state. This is declared, not assumed (section
5).

**A9. The line is checked by the Director.** A fixed panel of situations, written in the game's
categories, is kept with the content. When the model's pin or a form changes, the panel's odds are
shown to the Director before the change ships. No number passes or fails it.

## 4. The mathematics, stated plainly

In Lawvere's paper of 1962 a decision problem is an observation followed by a decision rule, each a
probabilistic mapping, and they compose by summing over what lies between (research note 32). Here,
for one kind of actor:

- the observation is the sheet: a deterministic map from the closed state to what that actor may
  know;
- the decision rule is a map from sheets to distributions over the finite menu. The model supplies
  its values, one sheet at a time; the ranking of A7 is the same kind of map with all mass on one
  act;
- Amendment AJ's kernel realizes it: exact mass over a finite, typed list, one draw keyed by seed,
  period, rule and subject, written to the actor's own node only, with a receipt;
- the engine's transition is a deterministic map and composes after it.

Three statements hold by construction, and tests pin them. The same seed and the same recorded odds
give the same history. Removing the model changes odds, never what is possible. An actor's memory
lives in its sheet, never in the model, which keeps nothing between questions (note 32: "long memory
lives in OBJECTS").

## 5. What changes in the law (drafted separately, for signature)

- The Game Design Standard, section 5 ("never a hand in it"; "the LLM never touches the input
  path"): a decision model may touch the input path at one seam, the recorded odds of non-player
  actors' choices.
- The Constitution ("AI must not adjudicate mechanics"): unchanged in what it forbids; one sentence
  says a pinned decision model may supply the masses of an actor's choice from what that actor may
  know.
- Amendment AJ and ADR248: an actor's choice is a kernel on the actor's own node; its masses may be
  read from a recorded answer; actors' kernels in one period are declared independent given the
  closed state. Intents stay deterministic: the intent reads the act the kernel wrote.
- Amendment AM: unchanged. A7's fallback carries no steepness or threshold; the model's odds are one
  actor's choice, never a population's response.
- The storm change of the same day is in the same document.

## 6. What was measured (27 November, on the development machine)

A card of 2021 (RTX 3060, shared), the publisher's code, no compile step (it fails on the PyTorch
build this driver allows): 70 to 130 ms an actor, so a thousand actors take one to two minutes. The
same question gives bit-identical odds across runs on one machine. Asked among fifteen other
questions the same question moved by up to 0.107. On 29 real workplaces from the bench it expects
"no change" and recognises a stop; it does not reproduce the engine's rules, and it is not asked to.
Told the ruled aims, eight hand-written actors leaned the way their aims point. The weights are 3.84
GB, the runtime is Python, and the licence allows commercial use only under 10 million dollars of
yearly revenue.

## 7. Approaches

1. **Odds beside the turn (chosen).** The model is a separate, optional process that fills a sheet
   of odds between periods. The engine reads the sheet as an input. It keeps the engine pure, the
   replay exact and the game whole without the model.
2. **The model inside the client.** No second process. But the publisher ships Python only, the
   client is Rust, and a port of the network would be work on a moving target. It can follow if a
   native build appears.
3. **Odds baked ahead.** Ask the model over a grid of situations and ship the table. No weights for
   the player, but an actor's sheet is too rich for a grid, and a table is the unreadable matrix
   that note 32 warns about.

## 8. Calls made here, to check

1. **Rules already ruled stand, so firms get dice only where their rules leave a choice.** The first
   actors with dice are the public bodies (aims ruled on 27 November) and the organizations, as each
   is built.
   The City PD may roll (ruled 28 November, "It may roll (Recommended)"; ADR329). Which open case
   the City PD visits becomes its first rolled choice, inside the same budget, jurisdiction and
   knowledge limits as today (ADR291). It is the first state actor a player meets, so the dice reach
   the screen there first. Without the model it visits the case its own ranking puts first.
2. **The odds an actor faced are earned knowledge,** not shown by default (ADR182: structure public,
   magnitudes earned).
3. **Ending the turn waits for the odds,** with what is still being worked out shown; a setting lets
   a player not wait, and those actors then take their ranking. Either way it is recorded.
4. **The model is an optional download under its own licence,** never part of the game's files (the
   AGPL and CC0 ruling).
5. **One model for every actor.** A different model for a kind of actor would be a change of pin,
   shown on the panel first.

## 9. Left to the plan

The form of a sheet and of a menu for each kind; the store of recorded odds and its place in the
period's envelope; the process that asks the model and its pin; how many actors a turn can ask on
what hardware, with the compile step where it works; the card-against-processor difference and what
it means for sharing a campaign between machines; the panel's first situations.
