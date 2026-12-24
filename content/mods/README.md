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
