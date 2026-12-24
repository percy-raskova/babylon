//! Value against price, and the imperial rent that leads it (ADR420 R7 to R9, K8, K9). Read as a period closed.
//! No rule reads either.

use babylon_kernel::opposition::Sides;

/// The key of the opposition of a workplace's or a home's labour to the money it gets for it.
pub const VALUE_AGAINST_PRICE: &str = "value-against-price";
/// The key of the opposition that leads on screen: hours given for pay against the hours in what the pay bought.
pub const IMPERIAL_RENT: &str = "imperial-rent";

/// The basis points of a whole trade.
pub const WHOLE_TRADE_BPS: u64 = 10_000;

/// One member's labour in a period and the money it got out of the period's new value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LabourAndMoney {
    /// Micro-hours that make value.
    pub micro_hours: u64,
    /// In micro-units of money. None for a home. Below zero after a loss larger than the wages.
    pub money_micros: i128,
}

impl LabourAndMoney {
    /// A workplace. `value_bps` is the part of its trade's hours that makes value, from the scenario's data file:
    /// a whole trade for food, none for one that only lends. `new_money_micros` is its wages and its operating
    /// income. `used_up_micros` is what it used up in the period, supplies and wear: the part of it that goes with
    /// hours that make no value passes into no good and is paid out of the workplace's share of value. None past
    /// the integers' range, or for a share above a whole trade.
    #[must_use]
    pub fn workplace(
        worked_hours: u64,
        value_bps: u64,
        new_money_micros: i128,
        used_up_micros: u64,
    ) -> Option<Self> {
        let taking_bps = WHOLE_TRADE_BPS.checked_sub(value_bps)?;
        let paid_from_share =
            i128::from(used_up_micros) * i128::from(taking_bps) / i128::from(WHOLE_TRADE_BPS);
        Some(Self {
            // An hour's basis point is a hundred micro-hours, so no hour is rounded.
            micro_hours: worked_hours.checked_mul(value_bps)?.checked_mul(100)?,
            money_micros: new_money_micros.checked_add(paid_from_share)?,
        })
    }

    /// A home: the unpaid hours worked in it, and no money.
    #[must_use]
    pub fn home(unpaid_hours: u64) -> Option<Self> {
        Some(Self {
            micro_hours: unpaid_hours.checked_mul(1_000_000)?,
            money_micros: 0,
        })
    }

    /// The hours given against the hours the money stands for, both times the world's money, so that both stay
    /// whole. Where B leads, the member gets labour from others. None past 128 bits.
    #[must_use]
    pub fn sides(&self, melt: &Melt) -> Option<Sides> {
        let given = u128::from(self.micro_hours).checked_mul(melt.money_micros)?;
        let got = self
            .money_micros
            .unsigned_abs()
            .checked_mul(u128::from(melt.micro_hours))?;
        if self.money_micros < 0 {
            return Some(Sides {
                a: given.checked_add(got)?,
                b: 0,
            });
        }
        Some(Sides { a: given, b: got })
    }
}

/// The money that an hour of labour stands for in one period: the sums over every member, homes included. Kept as
/// its two parts and never as a rounded rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Melt {
    /// Never zero.
    pub money_micros: u128,
    /// Paid and unpaid. Never zero.
    pub micro_hours: u64,
}

impl Melt {
    /// The MELT of these members, or none without hours or without money above zero.
    #[must_use]
    pub fn of(members: &[LabourAndMoney]) -> Option<Self> {
        let mut money = 0_i128;
        let mut hours = 0_u64;
        for member in members {
            money = money.checked_add(member.money_micros)?;
            hours = hours.checked_add(member.micro_hours)?;
        }
        let money_micros = u128::try_from(money).ok().filter(|sum| *sum > 0)?;
        (hours > 0).then_some(Self {
            money_micros,
            micro_hours: hours,
        })
    }
}

/// The hours that people gave for their pay, and the hours of labour in what the pay bought, in micro-hours. The
/// same two amounts as a class body's and a region's, so that rent has one source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PayInHours {
    pub given: u128,
    pub bought: u128,
}

impl PayInHours {
    /// A country's own reading. B less A is its imperial rent.
    #[must_use]
    pub const fn sides(&self) -> Sides {
        Sides {
            a: self.given,
            b: self.bought,
        }
    }

    /// First world against third: what an hour's pay buys in the third (A) against the first (B), each times both
    /// sums of hours given. An hour's pay in the first world buys B over A times what one buys in the third. None
    /// past 128 bits.
    #[must_use]
    pub fn differential(first: &Self, third: &Self) -> Option<Sides> {
        Some(Sides {
            a: third.bought.checked_mul(first.given)?,
            b: first.bought.checked_mul(third.given)?,
        })
    }

    /// The hours that an hour's pay buys, in millionths, or none where no hours were given.
    #[must_use]
    pub fn an_hour_buys(&self) -> Option<u128> {
        self.bought.checked_mul(1_000_000)?.checked_div(self.given)
    }
}

/// A country's gain in labour over a period, in micro-hours: the labour its money commands on the world's rate, its
/// profits from abroad included, less the labour it gave, unpaid work included. Over the world each part sums to zero.
///
/// The parts are not measured alike. Profit is money turned into hours at the world's average. Trade is the labour
/// recorded in the goods and services themselves, which counts no unpaid work. So their sizes compare roughly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LabourGain {
    /// Profits that came in from other countries less those that went out.
    pub profit_from_abroad: i128,
    /// The hours in the goods and services that came in less the hours in those that went out.
    pub trade: i128,
    /// What no border crossing shows: a country's own work selling for more of the world's money than its hours.
    pub rest: i128,
}

impl LabourGain {
    /// `own` is the country's labour and the new money of its workplaces; `profit_micros` is what came in from
    /// abroad as profit less what went out; `trade_micro_hours` the same of the hours in what crossed its border.
    /// None past 128 bits.
    #[must_use]
    pub fn of(
        own: &LabourAndMoney,
        profit_micros: i128,
        trade_micro_hours: i128,
        melt: &Melt,
    ) -> Option<Self> {
        let hours = i128::from(melt.micro_hours);
        let money = i128::try_from(melt.money_micros).ok()?;
        let at_the_rate = |micros: i128| micros.checked_mul(hours)?.checked_div(money);
        Some(Self {
            profit_from_abroad: at_the_rate(profit_micros)?,
            trade: trade_micro_hours,
            rest: at_the_rate(own.money_micros)?
                .checked_sub(i128::from(own.micro_hours))?
                .checked_sub(trade_micro_hours)?,
        })
    }

    /// The three together.
    #[must_use]
    pub fn whole(&self) -> Option<i128> {
        self.profit_from_abroad
            .checked_add(self.trade)?
            .checked_add(self.rest)
    }
}

#[cfg(test)]
#[path = "value_price_tests.rs"]
mod tests;
