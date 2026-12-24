//! Chance: one stream for each use of it.

/// What a roll is for. Each has a sequence of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// Who we start with and which ties are sour.
    Setup,
    /// How we started.
    Origin,
    /// The order of the deck.
    Deck,
    /// The situation of a turn and whom it falls on.
    Sit,
    /// The State's next step.
    State,
    /// The fascists' next step.
    Fash,
    /// Whose pay is cut.
    Fall,
    /// Whether a fight is won.
    Play,
    /// The three cards offered after a win.
    Reward,
    /// Whether the crisis breaks this turn.
    Break,
    /// A bot's own choices, which no rule reads.
    Bot,
}

impl Stream {
    const COUNT: usize = 11;

    const fn name(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Origin => "origin",
            Self::Deck => "deck",
            Self::Sit => "sit",
            Self::State => "state",
            Self::Fash => "fash",
            Self::Fall => "fall",
            Self::Play => "play",
            Self::Reward => "reward",
            Self::Break => "break",
            Self::Bot => "bot",
        }
    }
}

/// The dice of one game: a seed, and how often each stream was rolled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dice {
    seed: String,
    rolled: [u32; Stream::COUNT],
}

/// A hash that spreads every bit of a short text over 32 bits.
fn hash(text: &str) -> u32 {
    let mut found: u32 = 2_166_136_261;
    for byte in text.bytes() {
        found = (found ^ u32::from(byte)).wrapping_mul(16_777_619);
    }
    found = (found ^ (found >> 15)).wrapping_mul(2_246_822_507);
    found = (found ^ (found >> 13)).wrapping_mul(3_266_489_909);
    found ^ (found >> 16)
}

impl Dice {
    /// The dice of `seed`, with nothing rolled. Only its ASCII text is read by the table's screen.
    #[must_use]
    pub fn new(seed: &str) -> Self {
        Self {
            seed: seed.to_owned(),
            rolled: [0; Stream::COUNT],
        }
    }

    /// The seed.
    #[must_use]
    pub fn seed(&self) -> &str {
        &self.seed
    }

    /// The next number of `stream`, from 0 up to but not 1.
    pub fn roll(&mut self, stream: Stream) -> f64 {
        let count = &mut self.rolled[stream as usize];
        *count += 1;
        let text = format!("{}|{}|{count}", self.seed, stream.name());
        f64::from(hash(&text)) / 4_294_967_296.0
    }

    /// One of `list`, each as likely as its weight; `None` where no weight is over 0.
    pub fn pick<T: Copy>(
        &mut self,
        stream: Stream,
        list: &[T],
        weight: impl Fn(T) -> f64,
    ) -> Option<T> {
        let weights: Vec<f64> = list.iter().map(|item| weight(*item).max(0.0)).collect();
        let sum: f64 = weights.iter().sum();
        let mut left = self.roll(stream) * sum;
        if sum <= 0.0 {
            return None;
        }
        for (item, weight) in list.iter().zip(weights) {
            left -= weight;
            if left < 0.0 {
                return Some(*item);
            }
        }
        list.last().copied()
    }

    /// One of `list`, each as likely as any other.
    pub fn any<T: Copy>(&mut self, stream: Stream, list: &[T]) -> Option<T> {
        self.pick(stream, list, |_| 1.0)
    }

    /// Puts `list` in a random order.
    pub fn shuffle<T>(&mut self, stream: Stream, list: &mut [T]) {
        for at in (1..list.len()).rev() {
            let with = self.below(stream, at + 1);
            list.swap(at, with);
        }
    }

    /// A place among `count`, for a count that a hand or a deck can have.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "count is the length of a deck, and the product lies from 0 up to but not count"
    )]
    fn below(&mut self, stream: Stream, count: usize) -> usize {
        (self.roll(stream) * count as f64).floor() as usize
    }
}
