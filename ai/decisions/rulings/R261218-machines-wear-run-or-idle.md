+++
date = "2026-12-18"
topics = ["machines"]
how = "typed"
said = ["idle and running machines should both wear out with age, and you could just use IRS depreciation schedules or something like that as a baseline", "Do whatever one will make it a better game"]
where = "Director, 2026-12-18"
ledger = "1"
changes = ["ADR268: idle machines wear too"]
+++
# Machines wear out with age, run or idle, by IRS class life

Machines wear out with age whether they run or stand idle, with lifespans taken from the IRS depreciation schedules ("idle and running machines should both wear out with age, and you could just use IRS depreciation schedules or something like that as a baseline"). The curve was left to the build ("Do whatever one will make it a better game"): straight-line transfer of value over the IRS class life (Rev. Proc. 87-56 asset classes), not the MACRS accelerated percentages, because MACRS front-loading is a tax incentive, not physical or moral wear, and a straight line is easier for a player to read. Replaces the rule that only running machines wear (ADR268: idle and moral depreciation not modelled).
