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
