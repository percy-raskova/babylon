# The 17 changes of a tie between two groups

Copied word for word on 25 December 2026, before the old papers left the tree. The first part is
from `specs/002-dialectical-field-topology/spec.md` (FR-010 and FR-014 to FR-016). The table is from
`docs/reference/dialectical-field-topology.rst`. Both stand in commit `0a079d3df`.

These rules ran in the old engine. They wait for the work on ties between groups, which keeps the 17
changes. The numbers in the table belong to the old engine's scales, so nobody should copy them into the game.

## The changes and their conditions

- **FR-010**: Permissible edge mode transitions MUST be defined as a directed state machine across five modes: EXTRACTIVE, TRANSACTIONAL, SOLIDARISTIC, ANTAGONISTIC, and CO-OPTIVE. The initial transitions:
  - EXTRACTIVE to ANTAGONISTIC: extraction contested (exploitation contradiction at source exceeds threshold AND df/dt > 0)
  - EXTRACTIVE to TRANSACTIONAL: extraction broken (organizing success event)
  - EXTRACTIVE to CO-OPTIVE: concessions offered to prevent resistance (extracted party's antagonism accumulator exceeds threshold AND extracting party has distributable surplus)
  - TRANSACTIONAL to SOLIDARISTIC: mutual aid established (organizing work event with sustained duration)
  - TRANSACTIONAL to ANTAGONISTIC: market failure (crisis event)
  - TRANSACTIONAL to EXTRACTIVE: power asymmetry emerges (wealth differential exceeds threshold)
  - TRANSACTIONAL to CO-OPTIVE: one party gains enough power to offer above-market benefits for loyalty (power asymmetry increases past threshold)
  - SOLIDARISTIC to TRANSACTIONAL: solidarity degrades under pressure (crisis intensity > edge resilience)
  - SOLIDARISTIC to ANTAGONISTIC: betrayal (betrayal event)
  - ANTAGONISTIC to TRANSACTIONAL: conflict resolved (negotiation or exhaustion event)
  - ANTAGONISTIC to SOLIDARISTIC: shared enemy produces alliance (united front event — requires common external antagonist AND pre-existing transactional edges between parties)
  - ANTAGONISTIC to ANTAGONISTIC: conflict persists (default when no resolution met)
  - ANTAGONISTIC to CO-OPTIVE: conflict resolved through concession rather than victory (negotiation event with asymmetric outcome — one party gives more than it gains). This is "reform" — resolving antagonism through co-optation rather than structural change.
  - CO-OPTIVE to TRANSACTIONAL: co-optation normalizes into pure market relations (concessions become expected "market rate" rather than political pacification). This is successful hegemony — co-optation becomes invisible.
  - CO-OPTIVE to ANTAGONISTIC: **the critical transition** — material basis for co-optation erodes (crisis, declining imperial rent, austerity). Whether resulting antagonism is directed upward (revolutionary) or laterally (fascist) depends on solidarity topology. This is the George Jackson bifurcation operating on CO-OPTIVE breakdown.
  - CO-OPTIVE to SOLIDARISTIC: the rarest and most strategically important transition — co-opted party recognizes co-optation *as such* and chooses class solidarity over material benefit. Requires both political education (recognizing co-optation) and existing solidaristic edges across the colonial divide (having somewhere to go).
  - CO-OPTIVE to EXTRACTIVE: concessions withdrawn but power asymmetry remains (relationship reverts to pure extraction without ameliorating material flows)
  - Transitions not listed (e.g., EXTRACTIVE to SOLIDARISTIC directly) are prohibited; they require passing through intermediate states.

### What a concession holds down

- **FR-014**: Each CO-OPTIVE edge MUST declare which contradiction fields it suppresses (one or more of: exploitation, immiseration, imperial rent, displacement). The suppression applies to the temporal derivative df/dt of the declared fields at the co-opted node. For example, an imperial rent CO-OPTIVE edge suppresses exploitation and immiseration, while a welfare state CO-OPTIVE edge suppresses immiseration only. The suppression factor MUST be proportional to the material magnitude of concessions flowing along the CO-OPTIVE edge. When the CO-OPTIVE edge degrades or transitions to another mode, the suppression lifts and the affected contradiction accumulators resume their trajectories.
- **FR-015**: CO-OPTIVE edges MUST be a named mechanism in the continuity accounting system (FR-009). The continuity residual at a co-opted node MUST show the difference between the expected contradiction (based on material conditions) and the observed contradiction (suppressed by co-optation). This residual is the "latent contradiction" — contradiction that is suppressed in expression but not resolved in substance. When co-optation breaks down, the latent contradiction MUST be released, producing a spike in df/dt.
- **FR-016**: During periods of stable co-optation, the principal contradiction identification (FR-008) MUST account for the fact that co-optation suppresses df/dt of the exploitation field. The principal contradiction may appear to be something other than exploitation precisely because co-optation has suppressed exploitation's first derivative. When co-optation breaks down, exploitation's df/dt spikes and it reasserts itself as principal. This "return of the repressed" dynamic MUST be observable in the tick summaries.

## The old engine's thresholds

| From | To | Condition (summary) | Priority |
| --- | --- | --- | --- |
| EXTRACTIVE | ANTAGONISTIC | Exploitation >5.0 AND rising | 10 |
| EXTRACTIVE | TRANSACTIONAL | Exploitation <2.0 | 5 |
| EXTRACTIVE | CO_OPTIVE | Exploitation >3.0, rent >2.0 | 8 |
| TRANSACTIONAL | SOLIDARISTIC | Exploitation <2.0 both sides | 5 |
| TRANSACTIONAL | ANTAGONISTIC | Immiseration rising >1.0 | 10 |
| TRANSACTIONAL | EXTRACTIVE | Exploitation >5.0 | 7 |
| TRANSACTIONAL | CO_OPTIVE | Imperial rent >3.0 | 6 |
| SOLIDARISTIC | TRANSACTIONAL | Immiseration >6.0 | 5 |
| SOLIDARISTIC | ANTAGONISTIC | Exploitation spike >3.0 | 10 |
| ANTAGONISTIC | TRANSACTIONAL | Exploitation falling AND <3.0 | 5 |
| ANTAGONISTIC | SOLIDARISTIC | Exploitation >7.0 both sides | 8 |
| ANTAGONISTIC | CO_OPTIVE | Rent >3.0, not rising | 6 |
| CO_OPTIVE | TRANSACTIONAL | Exploitation <2.0, not rising | 5 |
| CO_OPTIVE | ANTAGONISTIC | Exploitation rising >1.0 | 10 |
| CO_OPTIVE | SOLIDARISTIC | Exploitation >5.0 both sides | 3 |
| CO_OPTIVE | EXTRACTIVE | Imperial rent <1.0 | 7 |
| ANTAGONISTIC | ANTAGONISTIC | Persistence (no resolution) | — |

Changes that the table does not name are forbidden. They need the steps between. When several can
happen at once, the one with the highest priority happens.
