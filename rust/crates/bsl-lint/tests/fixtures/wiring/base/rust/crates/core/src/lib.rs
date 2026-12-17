//! Fixture core crate.

pub fn record() -> Vec<u8> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    const FLOATING: &str = include_str!("../../../../content/scenarios/floating.bsl");

    fn uses_floating() -> &'static str {
        FLOATING
    }
}
