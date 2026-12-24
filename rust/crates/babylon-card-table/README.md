# babylon-card-table

The rules of the card table: a hand, a turn, six groups of people and the nine ties between them,
a State and a fascist crew that show their next step, and a crisis that breaks between turn 7
and 9. It is a trial, to find out whether a turn is fun before the real cards are written.

`babylon-client --card-table` opens it in a window. A word after the flag is the seed of the first
game. No campaign, runtime or database stands behind it, and it saves nothing.

## What holds here

- The crate draws nothing and depends on nothing. A window or a bot asks `Game` what can be done
  and hands it a `Move`.
- A group's answer is counted, never rolled. Chance is only in the draw, in the fights a card says
  it rolls, and in what the other side does.
- A strike isn't rolled (`Game::weighs`), and the player sees both sides before playing one. The boss
  weighs what a walkout costs against what the raise costs, as the strike forecast shows them (ADR349).
  Those who refuse to pay win once they hold back more than the ones on top can go without, as a
  landlord gives way when it can't pay its lender (ADR430).
- The State's file never shrinks. Pages of it go cold, so that the State works from fewer of them,
  and it gets back to one each turn.
- Every die comes from the seed. Each kind of die has a stream of its own, so one more draw in
  one place changes nothing elsewhere.
- `tests/same_games.rs` plays 30 games that the first table, a page in JavaScript, wrote down. The
  same seeds and choices must give the same games.

## Every number is made up

| Made up here | What takes its place | Where it comes from |
| --- | --- | --- |
| Six groups of 100 people | The household groups of a county and their persons | Class rules (ontology) |
| Whether a group has something to lose | What its class owns, and whether it has lasting access to wage work | Class rules (ontology) |
| The three pulls on a group, and where it stands | The orientation of its persons: movement, going along, fascism, stranded | Class rules (ontology) and the pulls of the social topology |
| The nine ties and what each does | Ties between households, workplaces and homes, and whether pay buys one side more than it works | Social topology |
| Pay, 1 to 4 | The hours that imperial rent adds to what a group's own pay buys | Imperial rent; its picture, Φ, from look and feel |
| Pay cuts, and the turn the crisis breaks | Regions that break away, and what the county pays | Imperial rent |
| Hours, money and members | The organization's hours, its treasury and its members | Already in the game |
| The State's file and its steps | The police agency's attention and its repertoire | Already in the game |
| The odds of a fight | The strike and Contact rules | Already in the game |
| The fascists' recruits and their steps | The fascist organization's own acts | Not in the game yet |

## The bots

`cargo run --release -p babylon-card-table --example bots -- ends 300` plays 300 games with each bot
and prints how they end. `early`, `opens`, `cards` and `starts` print other tables, and `name=value`
tries another number. The example's own notes say what each one shows.
