# Mods

Put a BSL rule file in this folder to add its rules to the next new national
game (`national-world` or `national-world-classes`).

```bash
mise run play -- --new --preset national-world
mise run play -- --new --preset national-world --mods /absolute/path/to/my-mods
```

The launcher passes this folder to the runtime as `--mods`. The runtime reads
each `*.bsl` file directly in the folder, in byte order of the file names. It
does not read other files or subfolders.

## What the runtime records

A new game captures the shipped rules and then each mod file. A comment names
each file. The campaign keeps those bytes. Open and replay run the captured
rules. A later change to this folder does not change an existing campaign.

## What the runtime refuses

The runtime refuses a new game if a mod file:

- does not parse, holds no rule, or declares an `(intrinsic …)`;
- invokes a native operation such as `(material-cycle)`;
- uses a rule id that a shipped rule or another mod uses;
- fails the BSL checker: types, declared fields, anchors, bounds and fuel;
- fails the governance tables. A `mechanic` can write any declared field
  except the frozen geography fields. An `intent`, `recognizer` or
  `external-event` rule can write only an effect that
  `GOVERNED_EFFECT_ALLOWANCES` allows for its rule id. A rule id in
  `GOVERNED_RULE_ATTRIBUTIONS` must declare that row's role and evidence.

The game engine owns some fields, such as the company portfolio and staffing
fields. A mod that writes one of these fields fails when the game founds.

A mod adds rules only. It cannot declare fields, change a shipped rule or
remove one.

## Cut a region abroad off

Each region abroad is a `REGION` node. `region/code` is its number: 1 Canada,
2 Mexico, 3 China, 4 Russia, 5 India, 6 Japan, 7 the European Union, 8 the rest
of Europe, 9 Latin America and the Caribbean, 10 West Asia and North Africa,
11 Africa south of the Sahara, 12 the rest of Asia and the Pacific.

`region/shipped-grams` is what it sent the country in the last period. The engine
writes that field, and a mod can only read it. To limit a region, set
`region/limited` to 1 and `region/limit-grams` to the most it may send in a
period. The limit holds until a rule sets `region/limited` to 0. Anchor the rule
`:after metabolism`: it runs once the period has closed, and the next period's
goods move under it:

```lisp
(rule my-mod/china-stops-shipping
  :role mechanic
  :evidence designed
  :material-basis "From period 27 China sends the country nothing."
  :fuel 64
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field region/code))
  (when (and (= period 26) (= code 3)))
  (effects
    (update-node self region/limited (set 1))
    (update-node self region/limit-grams (set 0))))
```

Regions also break away in the game itself, once a region's movement outweighs
its police (`content/scenarios/national/labour-access.bsl`). A mod can move that
race. `region/members` is the number of people in the movement,
`region/police-bps` the part of taxes that pays the police, `region/recruit-hours`
the hours it takes to win one person over, and `region/holder` who holds the
region: 1 its own owners, 2 rulers on a cut of what leaves, 3 its working people.
Only a region with holder 2 can break away.

## Wear the land out, or heal it

Each place's farmland is a `LAND` node. `land/code` is the state's FIPS number
(26 is Michigan), 72 for Puerto Rico and the Virgin Islands, or 100 and the
region's number from the list above. `land/soil` is the soil against the day the
game opened, in parts per billion: 1000000000 is all of it, 500000000 is half.
`land/ceiling` is the most it can come back to, in the same parts. Each period
the game's own rule (`content/scenarios/national/soil.bsl`) wears the soil by
how hard the land was worked and lets some come back, and worn soil makes the
same food take more hours (`land/hours-factor`).

A mod can set `land/soil` and `land/ceiling`, and how land wears everywhere:
`land/pace` is how much comes back in a period (millionths), `land/open-wear` how
fast the opening's farming wears it against that (1000000 is even), and
`land/lasting-bps` the part of each loss that never comes back (10000 is all of
it). What the farms made, `land/batches`, `land/made` and `land/sent-abroad`, is the
engine's, and a mod can only read it.

Members of the player's organization can tend common land. The engine writes the
hours they gave in `land/common-hours`. The game's rule turns them into soil and
into `land/common-food`, the units of food that go to the households of the
organization's county, first to those that would go without. `land/hand-yield` is
the food an hour grows, in millionths of a unit, and a mod can set it, or set
`land/common-food` itself. Anchor the rule `:after metabolism`:

```lisp
(rule my-mod/dust-bowl
  :role mechanic
  :evidence designed
  :material-basis "In period 27 the wind takes half of Oklahoma's soil."
  :fuel 64
  (anchor :after metabolism)
  (bindings
    (binding period :tick)
    (binding code :field land/code))
  (when (and (= period 26) (= code 40)))
  (effects
    (update-node self land/soil (set 500000000))))
```

## A rule

```lisp
(rule my-mod/organization-period
  :role mechanic
  :evidence designed
  :material-basis "Each organization records the last period it saw."
  :fuel 512
  (anchor :after ooda)
  (bindings
    (binding current-period :tick)
    (binding county :field organization/county-fips))
  (effects
    (update-node self organization/county-fips (set current-period))))
```

The rule runs each period at its anchor in the causal schedule. Rules on the
same slot run in byte order of their ids.
