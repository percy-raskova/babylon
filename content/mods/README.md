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
