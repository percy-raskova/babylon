# Wiki tooltips and live pages: the plan

**Issue:** PER-413 (GitHub #1233). **Branch:** `claude/project-thread-d4hnz1`. **Target:** a first
slice in the 8 January build, sharing build turns with the Wayne line.

## What the Director asked for (2026-12-14)

- Victoria 3 style tooltips. Hovering over a game thing (a business, City PD, a class, a strike, a
  county) opens a box of its live facts. Words in that box can be hovered in turn, for two or three
  layers. The last layer sends the player to the wiki page.
- A wiki page is baseline text plus the same boxes, placed into it by a template (minijinja, the
  Rust Jinja, already a dependency of `babylon-persistence`).
- Tooltips read the client's in-memory state, so they open at once. Pages read Postgres views when
  they open. Add views where they are missing, and indexes on the keys the views are read by.
- Claude writes all baseline text.
- Still open with the Director: whether county text may be adapted from Wikipedia (CC BY-SA 4.0)
  given the CC0 content ruling. County text for the 3,143 counties is not in this slice.

## How Victoria 3 does it (read from the local install, 2026-12-14)

`game/common/defines/jomini/00_tooltips.txt` and `game/localization/english/settings_l_english.yml`:

- Opens after 0.3 s of hover (`OPEN_DELAYED_TIME`). Closes 0.2 s after the pointer leaves
  (`CLOSE_TIME`).
- Lock modes the player picks: mouse tendency (locks when the pointer moves toward the box), timer
  lock, action lock (middle mouse, `MIDDLE_MOUSE_LOCK_TIME` 0.25), timer or action. A locked box
  gets a solid border; inside it the player hovers the next link.
- The stack of open boxes is tinted darker the deeper it sits (`TOOLTIP_TINT_RGBA`: 1.0, 0.8, 0.6).
- The box follows the pointer only when it moved 10 px within 0.2 s.
- Long lists put the rest into a nested "more" tooltip.

**Ours:** timer or action lock. Open after 0.3 s, lock after the pointer rests 0.5 s on the box's
anchor or at once on a middle click, close 0.2 s after leaving an unlocked box. At most three layers.
In the third layer a link does not open a fourth box: it reads "open page" and a click opens the
wiki page. The deeper layers use the theme's steel ramp in place of a tint.

## Architecture

The client rules in `docs/agents/client-interface.md` bind: no mode booleans (UI-01), one reducer
for navigation (UI-02), controls from the kit (UI-06), one loader pattern (UI-07), one subject
identity `ArchivePageRef` (UI-08), the view sets what is shown (UI-09).

1. **Kit: `babylon-interface/src/kit/tooltip.rs`.** Knows nothing of game subjects. An entity with
   `TooltipAnchor(TooltipKey)` and `Hovered` opens a layer. `TooltipStack` holds up to three layers,
   each `Opening`, `Open` or `Locked` with its timers. When a layer opens, the kit spawns the box
   plate and writes `TooltipBodyRequested { layer, key, body }`; the client fills the body. A click
   on an anchor in the last layer writes `TooltipPageRequested { key }`.
2. **Client: `babylon-client/src/tooltip/`.** Encodes `ArchivePageRef` as the key. A provider per
   subject kind composes the short form from in-memory resources (`OrganizerClient`'s view, the
   county review, City PD encounters, the strike and meeting notices) into `DossierSegment` rows.
   Link segments become nested anchors. A page request goes to the navigation reducer, which opens
   the wiki panel on that subject.
3. **Anchors on screen.** The organizer screen's subjects (organization, workplace, committee,
   neighbourhood group, aid partners, contributors), City PD, the strike, the county, then the
   names inside reports and readings.
4. **Pages for new kinds.** City PD (an agency), a strike, a class. Each new `ArchiveSubjectKind`
   needs a producer and an ADR (ruling of 2026-11-28). Each gets cards (`wiki/cards/`), a view in
   `current_views.sql` where none exists, and indexes on the view's lookup keys.
5. **Page templates.** One template per subject kind, `wiki/templates/<kind>.md.j2`: baseline text
   with `{{ card("<kind id>") }}` and `{{ link(...) }}`. Strict undefined, no filters, rendered once
   per page open into text segments and card slots. The page shows the prose and draws each card
   slot with the card's full form. A card shows only what its read returns (ADR352).
6. **Baseline text.** For each Wayne subject kind, written by Claude, in the game's line.

## Order of work

| Step | What | Gate |
| --- | --- | --- |
| 1 | Kit tooltip widget, with headless tests of the timers, lock, depth and page request | `-p babylon-interface` tests, clippy, `check:client-interface` |
| 2 | Client tooltip module and providers for the organizer subjects | `-p babylon-client` tests |
| 3 | Anchors on the organizer screen, play check in the real client | scripted play check |
| 4 | ADR and subject kinds for City PD, strike, class; views and indexes; cards | persistence tests, live reader focus |
| 5 | Page templates and baseline text | client tests, play check |
| 6 | Pull request | `check:static`, the Python unit suite, the Rust gate |

Each step is one commit or more, pushed to the branch.

## Pages for City PD, a stoppage and a class (design of 2026-12-15)

**Choice.** `agency`, `stoppage` and `class` become *live* kinds of `ArchiveSubjectKind`. The wiki
names, templates and cards them like any other kind. The Archive stores nothing for them: its
constructors refuse a live kind, so none reaches a stored row or a hash.

**Where the cards read.** In the known-only view a card composes from the organizer view that the
client already holds in memory, the same facts its tooltip shows. The Director preferred this on
2026-12-14 ("pull everything from in-memory then, since that's where the state lies for the game").
In the full view a card reads the observer readers that exist. So the slice changes no SQL.

**Why no SQL.** Any SQL edit moves the schema marker, and a runtime refuses a database on another
marker. A view over the stored organizer receipts would strand every saved campaign and would
still show less than the tooltip, because pay, the fund, the forecast and the methods City PD used
on us are in no table that the known-only role can read. Views stay the way to serve past periods
later.

**Identity.**

| Kind | Id | Source |
| --- | --- | --- |
| agency | the actor id of City PD | `StateApparatus` events; `visitor_actor_id` of a visit |
| stoppage | `<organization actor id>-<called period>` | the strike notice's call |
| class | `<county FIPS>-<class tag>` | the county class hypergraph's edge |

**Cards.**

| Card | Question | Known view | Full view |
| --- | --- | --- | --- |
| agency-record | What has this agency done to us? | methods used, visits, detentions | same |
| agency-acts | What did this agency decide this period? | refused, names the full view | the period's events |
| stoppage-call | What did we ask, where, and can we hold? | call, ask, pay, fund, forecast | same |
| stoppage-record | Who stopped, and did the employer give way? | refused | the period's events |
| class-standing | How many households stand in this class here? | missing: nothing grants it yet | class hypergraph |
| class-ties | Which groups and owners share households with it? | missing, same reason | same read |

A City PD page in play never names a case or a member from its file, although the county's public
reasons count them.

**A fault the review found, fixed first.** The page painted any installed read of its subject, so a
full-view page stayed on screen after the player turned to the known-only view, and a full-view
read in flight could still install. A page now leaves when the view or the campaign changes.

**Order.** The decision record; the kinds and their refusal by storage; the pages, agency first;
the tooltip links and class anchors; a play check.
