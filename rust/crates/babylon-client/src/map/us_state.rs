//! The states of the map: what the first two digits of a county's code name.

/// The Census codes of the fifty states and the District of Columbia, in code order, with the name
/// each is known by.
const NAMES: [([u8; 2], &str); 51] = [
    (*b"01", "Alabama"),
    (*b"02", "Alaska"),
    (*b"04", "Arizona"),
    (*b"05", "Arkansas"),
    (*b"06", "California"),
    (*b"08", "Colorado"),
    (*b"09", "Connecticut"),
    (*b"10", "Delaware"),
    (*b"11", "District of Columbia"),
    (*b"12", "Florida"),
    (*b"13", "Georgia"),
    (*b"15", "Hawaii"),
    (*b"16", "Idaho"),
    (*b"17", "Illinois"),
    (*b"18", "Indiana"),
    (*b"19", "Iowa"),
    (*b"20", "Kansas"),
    (*b"21", "Kentucky"),
    (*b"22", "Louisiana"),
    (*b"23", "Maine"),
    (*b"24", "Maryland"),
    (*b"25", "Massachusetts"),
    (*b"26", "Michigan"),
    (*b"27", "Minnesota"),
    (*b"28", "Mississippi"),
    (*b"29", "Missouri"),
    (*b"30", "Montana"),
    (*b"31", "Nebraska"),
    (*b"32", "Nevada"),
    (*b"33", "New Hampshire"),
    (*b"34", "New Jersey"),
    (*b"35", "New Mexico"),
    (*b"36", "New York"),
    (*b"37", "North Carolina"),
    (*b"38", "North Dakota"),
    (*b"39", "Ohio"),
    (*b"40", "Oklahoma"),
    (*b"41", "Oregon"),
    (*b"42", "Pennsylvania"),
    (*b"44", "Rhode Island"),
    (*b"45", "South Carolina"),
    (*b"46", "South Dakota"),
    (*b"47", "Tennessee"),
    (*b"48", "Texas"),
    (*b"49", "Utah"),
    (*b"50", "Vermont"),
    (*b"51", "Virginia"),
    (*b"53", "Washington"),
    (*b"54", "West Virginia"),
    (*b"55", "Wisconsin"),
    (*b"56", "Wyoming"),
];

/// A state of the map, or the District of Columbia. It is the place of a row in [`NAMES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UsState(u8);

impl UsState {
    /// How many there are.
    pub const COUNT: usize = NAMES.len();

    /// The state that holds the county of this five-digit code. A territory's county has none.
    #[must_use]
    pub fn of_county(fips: &str) -> Option<Self> {
        let code = fips.as_bytes().get(..2)?;
        NAMES
            .binary_search_by(|(known, _)| known.as_slice().cmp(code))
            .ok()
            .and_then(|row| u8::try_from(row).ok())
            .map(Self)
    }

    /// The name of the state.
    #[must_use]
    pub fn name(self) -> &'static str {
        NAMES[self.row()].1
    }

    /// Whether the county of this code lies in the state.
    #[must_use]
    pub fn holds(self, fips: &str) -> bool {
        Self::of_county(fips) == Some(self)
    }

    /// The place of the state in code order.
    #[must_use]
    pub const fn row(self) -> usize {
        self.0 as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_codes_are_in_order_so_every_state_is_found_by_its_county() {
        assert!(NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (row, (code, name)) in NAMES.iter().enumerate() {
            let county = format!("{}001", std::str::from_utf8(code).expect("digits"));
            let state = UsState::of_county(&county).expect("a state of the table");
            assert_eq!((state.row(), state.name()), (row, *name));
            assert!(state.holds(&county));
        }
    }

    #[test]
    fn a_county_outside_the_states_has_none() {
        for fips in ["72001", "00001", "CAN", "2", ""] {
            assert_eq!(UsState::of_county(fips), None, "{fips}");
        }
        assert_eq!(
            UsState::of_county("26163").map(UsState::name),
            Some("Michigan")
        );
    }
}
