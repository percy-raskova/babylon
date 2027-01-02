# Mods

Put a file in this folder to change the next new national game
(`national-world` or `national-world-classes`). A `*.bsl` file adds rules. A
`*.toml` file changes figures. Neither needs the game to be built again.

```bash
mise run play -- --new --preset national-world
mise run play -- --new --preset national-world --mods /absolute/path/to/my-mods
```

The launcher passes this folder to the runtime as `--mods`. The runtime reads
each `*.bsl` and `*.toml` file directly in the folder, in byte order of the
file names. It does not read other files or subfolders.

## What the runtime records

A new game captures the shipped rules and then each mod file. A comment names
each file. The figures follow the game's own in the captured policy, each file
a row with its name. The campaign keeps those bytes. Open and replay run what
was captured. A later change to this folder does not change an existing
campaign.

## What the runtime refuses

The runtime refuses a new game if a file of rules:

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

A rule that writes a fraction into an `int` field, or a number below zero into
an `int extensive` one, stops the turn and names the field. Round the number
first.

In a loop such as `(fold sum (nodes NodeType/REGION) …)`, read the element's
field with `(field-of it region/…)`. A name from `bindings` holds the number of
the node the rule runs on, so the runtime refuses it inside a loop over that
same type.

A rule file adds rules only. It cannot declare fields, change a shipped rule or
remove one.

It also refuses a file of figures that changes a table not listed below, names a
trade the table does not have, gives a figure out of its bounds, or changes a
figure that another mod changes too. The message names the file and the figure.

## Change what a trade keeps in stock

`[stocks_by_trade]` says how much each trade keeps, in basis points of one turn:
10000 is what the trade uses, or makes, in 28 days. `supplies_bps` is what it
holds of its supplies when a turn ends. `finished_bps` is what a maker holds of
its own product. Write only the trades you change:

```toml
[stocks_by_trade]
supplies_bps = { food = 20000, energy_utilities = 15000 }
finished_bps = { food = 2500 }
```

With this, food makers and power companies outlast a strike at a supplier for
longer, and a strike at a food maker empties its own shelf sooner.

- `supplies_bps` goes from 10000 to 130000. Under 10000 a workplace could stop
  when nothing has gone wrong. The trades are `business_services`,
  `capital_goods`, `construction_housing`, `consumer_goods`,
  `energy_utilities`, `extraction`, `food`, `household_services`,
  `leisure_hospitality`, `manufacturing` and `public_provisioning`.
- `finished_bps` goes from 1 to 130000. The trades are `capital_goods`,
  `consumer_goods`, `extraction`, `food` and `manufacturing`.

The game's own figures are in `content/scenarios/national-rebuilt/game.toml`.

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

A region that breaks away also stops paying owners outside it. `region/profits-stay`
is 1 while that holds: what its workplaces earn for owners elsewhere goes to the
households that work in them. A mod can set it to 1 or 0 on any region.

## Change a jail or a prison

Each jail and prison is a `PRISON` node. `prison/code` is its number, its place
in `content/scenarios/national-rebuilt/prisons.toml`: 1 is Wayne County's jail.
The engine writes the hours of public work paid for (`prison/public-hours`), the
hours people put into the street (`prison/street-hours`) and the hours our members gave
(`prison/study-hours`, `prison/family-hours`) as a period closes. A mod that runs
`:after metabolism` can write them again, and next period's rules read what it
wrote. It can also write the prices: `prison/search-bps` is the part of the
officers' hours that breaks up organizing, `prison/recruit-hours` what it takes to
win one person over, `prison/control-capacity` the people one officer can hold by
force, and `prison/hold-bps` the part of the people held that holds a prison.
A prison with study or family hours has a line to the outside, and its people wait
until that part is organized before they rise.

```lisp
(rule my-mod/letters-to-every-prison
  :role mechanic
  :evidence designed
  :material-basis "Study groups outside write to every prison."
  :fuel 64
  (anchor :after metabolism)
  (bindings
    (binding study :field prison/study-hours))
  (when #t)
  (effects
    (update-node self prison/study-hours (set (+ study 400)))))
```

## Wear the land out, or heal it

Each place's farmland is a `LAND` node. `land/code` is the state's FIPS number
(26 is Michigan), 72 for Puerto Rico and the Virgin Islands, or 100 and the
region's number from the list above. `land/soil` is the soil against the day the
game opened, in parts per billion: 1000000000 is all of it, 500000000 is half.
Each period the game's own rule (`content/scenarios/national/soil.bsl`) wears the
soil by how hard the land was worked and adds what forms, and worn soil makes the
same food take more hours (`land/hours-factor`).

A mod can set `land/soil`, and how land wears everywhere: `land/pace` is how much
forms in a period (billionths of the whole), `land/open-wear` how fast the
opening's farming wears it against that (1000000 is even), and
`land/yield-loss-bps` the part of the harvest lost with all of the soil. The game
sets the real pace, 16272. Ten times that, 162720, makes the soil wear and form
ten times faster. What the farms made, `land/batches`, `land/made` and `land/sent-abroad`, is the
engine's, and a mod can only read it.

Where the well water under a state is published, `land/wells` is what is left of
the opening's, in parts per billion. The game's rule takes `land/wells-pumped`
from it each period, by how hard the farms work, and adds `land/wells-refill`.
`land/wells-loss-bps` is the part of the harvest lost with all of the water. A mod
can set all four. They are zero in a place with no published figure, so a mod can
give one to any state.

Members of the player's organization can tend common land. The engine writes the
hours they gave in `land/common-hours`. The game's rule turns them into soil and
into `land/common-food`, the units of food that go to the households of the
organization's county, first to those that would go without. `land/hand-yield` is
the food an hour grows, in millionths of a unit, and a mod can set it. Anchor the
rule `:after metabolism`:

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
