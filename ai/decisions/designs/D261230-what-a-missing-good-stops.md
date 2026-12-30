+++
date = "2026-12-30T14:00Z"
topics = ["production", "abroad"]
status = "accepted"
decided_by = "ADR510"
issue = "PER-425"
open = ["The words half and none are ours until the analysts' own ratings are read (Zenodo record 7113762). Only the table changes then.", "An office still outbids a hospital for goods it can work without. Who gets a short good is ADR330's to say, and this record leaves it alone.", "A good that no row names stops all the work, also where that is more than it would: food in an office, and the supplies of a public service, medicine and paper in one good. Once everyday goods had their real sellers, those supplies are what public services ran short of.", "A plan is cut for what is on the shelf and on its way. Goods bought after that still come, so a workplace can show no lack for work its plan already gave up."]
readings = []
changes = ["ADR510"]
sets = []
+++
# A missing good stops all, half or none of the work

A hospital short of medical supplies treats fewer people. It doesn't shut because the desks didn't come.

## Why

A workplace that had none of one thing it buys did no work, whatever the thing was. Clothes, furniture, medical and
office supplies are 2.5 in 100 of what a public service costs, and half of them come from abroad. When the regions left,
public services did up to 44 percent less in one 95-turn game, with too little of these goods on their shelves.

Nobody finds that outside the game. In 2020 IHS Markit had 30 analysts rate every input of 55 industries: can production
go on for two months without it? 74 in 100 weren't critical, 15 were, and 11 were important. Pichler and others (Journal
of Economic Dynamics and Control 144, 2022) ran the lockdown of 2020 with each rule. Where any missing input stops the
work, output fell by up to 60 percent, and they call that "a poor choice". The rule that fit the United Kingdom best
lets a critical input stop the work, an important one half of it and the rest none: -21.5 percent, where -22.1 was
measured. Parts do stop a plant: after the 2011 earthquake in Japan, US plants of Japanese firms lost output about one
for one with the parts they lost (Census working paper 15-28).

## Decision

R1. **Each pair of a trade and a good it buys** loses all, half or none of its work for the part of the good it lacks.
With 40 in 100 of a "half" good, 60 are missing and 30 of the work stops. An odd batch is lost.

R2. **It uses what it has.** The batches made without the good use none of it, and the product carries that much less of
the good's cost and hours. Nothing is made from nothing.

R3. **Once.** The cut is taken when the next turn's work is planned, off what custom and machines allow, so people are
hired for the work that is left. Carrying the plan out takes nothing off again. A service is different: a plan counts on
it, and what doesn't come cuts the work of the turn itself.

R4. **Goods that stop all of the work come first** where two processes of one workplace share a stock.

R5. **A stopped workplace starts again** without the goods it can spare.

R6. **The table** is `[[missing_goods]]` in game.toml, a row for each group of pairs with its source. A row that is ours
says `ours = true`. A pair that no row names stops all, as every pair did before.

R7. **Buying is as it was.** Public bodies never bid above the posted price and go short first (ADR330). Every buyer
keeps ordering what it would use in full supply.

R8. **The workplace's page says it:** what the workplace had, what its work needed, and the part of the work left undone.

R9. **The period's receipts name it,** for a good and for a service alike: the process, what it lacked and how many units.
What a process used is its recipe's need less those units. The balance of goods, the check of services and the labor
records each take them off, and refuse a period whose rows don't come to exactly what was used.

## The table

| Good | Trade | Stops | From |
| --- | --- | --- | --- |
| Lithium | cars | all | Percy, 30 December |
| Copper, chips, steel; cobalt | machines and cars; machines | all | the paper on parts from Japan |
| Iron ore | steel | all | the survey's example of a steel mill |
| Power | every trade | all | the survey: critical for 60 in 100 industries |
| Coal, oil and gas | power | all | ours |
| Clothes, furniture, medical and office supplies | care, public services | half | ours |
| The same | offices, cafes, building | none | ours |
| Restaurants, rented rooms, consultants | every trade | none | the survey's example, held for every trade by us |

## Not chosen

- **A part of the work for each good, by its share of the cost.** Lithium is a small part of a car's cost and stops it.
- **Goods in place of one another.** An office would buy other goods at higher prices. No source here gives by how much.
- **A bid that follows the table,** so that an office offers no more than the posted price for what it can spare. It is
  the likelier rule outside the game, and it changes who goes short first.
