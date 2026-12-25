+++
date = "2026-12-25T06:38Z"
topics = ["land"]
status = "accepted"
decided_by = "claude: it rounds the hours of ADR440's own rule and moves no pace; Percy said to merge it on 2026-12-25 (#1434)"
issue = "PER-405"
open = []
readings = []
changes = ["ADR440"]
+++
# A little wear costs a few farms an hour more, so the country's farms work what their soil asks

This changes how ADR440 rounds the hours of worn soil. The pace of the wear and everything else in ADR440 stays.

## Whole hours

A batch of food takes 124 hours and the circuit counts whole ones. Rounded alike everywhere, soil at the measured pace
would cost no work until a sixth of it was gone, and it did: 52 periods played the same to the last person with the
wear and without. So each farm rounds from its own share of an hour, taken from its identity: where a batch takes
124.03 hours, three farms in a hundred work 125 and the rest 124, and the country's farms together work what the soil
asks. A replay rounds the same.

## Measured

Over 52 periods on dev c7795e929, with homes and with orders that turn from a shut region (#1372), the soil wearing and
not. At period 52, with the six regions that can break away gone since period 46 to 52 in both, 160.1 million people are
at work at home against 160.2; the two games are never more than 0.27% apart. The largest fall in a period is 0.6% in
both, the largest rise 2.9%, the worst year -2.3% against -2.2%: inside ADR343's limits. The country's farms then work
226,900 hours a period more on 587.7 million, 0.04%, where their soil asks 212,700.

This takes the place of ADR440's figures at period 24, which were played before the hours were rounded this way.

## One place

A place has few farms, so its hours move by whole farms. At period 52 the farms of Puerto Rico and the Virgin Islands,
on 91% of their soil, work 41,500 hours a period more (0.8%), and Texas, on 96%, 27,100 (0.08%). New Mexico, on 92%, and
Michigan, on 99%, work none yet, where their soil asks 7,400 and 5,100: the sum over the country is right before each
place is.
