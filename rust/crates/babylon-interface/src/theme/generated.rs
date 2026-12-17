// Generated from tokens.json by tools/generate_interface_theme.py.
// Do not edit: change tokens.json and run `mise run interface:theme`.

/// A colour theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// The player's view: known facts only.
    Play,
    /// The observer's full view.
    Observer,
}

/// A colour token of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ColorToken {
    /// Dead space behind every plate and the page ground. Play: `palette::FIELD`. Observer: `observer_theme::INK`.
    Field,
    /// Fill of plates, cards and resting keys. Play: `palette::MUTED_DARK`. Observer: `observer_theme::PANEL`.
    Plate,
    /// Hovered rows, table headers and key faces: one step above `plate`. New in this system.
    PlateRaised,
    /// Fill of a plate that floats over the live map, so the map reads through dead space. From the dossier card: `FIELD.with_alpha(0.93)`.
    PlateGlass,
    /// The flat veil an overlay lays over the whole window while the world is not live: pause menu, settings, comparison. No blur. Never set text on it: a plate sits on it. New in this system.
    Scrim,
    /// Recessed wells and scroll regions cut into a plate: the field shows through.
    Well,
    /// Hard offset shadows with zero blur, and the foot line of chrome bars. Never a soft shadow.
    Shadow,
    /// Specular edge: the 2px top band of a chrome bar and the top and left bevel of a key.
    Chrome1,
    /// Bright steel: upper band of chrome bars, top and left bevel of plates and cards. Play: `DESIGN_BIBLE` 9b muted light. Observer: `observer_theme::GRAY`.
    Chrome2,
    /// Mid steel: lower band of chrome bars, bottom and right bevel of keys, any border that must be seen (3:1 on `field` and `plate`). New in this system.
    Chrome3,
    /// Dark steel: bottom and right bevel of plates, hairline dividers, hatch lines. Play: `palette::DIM`. Observer value new in this system. Decoration only: never text, never the only edge of a control.
    Chrome4,
    /// Text and icons on `chrome-1`, `chrome-2` and `chrome-3` bars. Play: `DESIGN_BIBLE` 9b selection text.
    OnChrome,
    /// Titles and body text on `field`, `plate`, `plate-raised` and `crimson-deep`. Play: `palette::BONE`. Observer: `observer_theme::PAPER`.
    Ink,
    /// Secondary text and field labels on `field`, `plate` and `plate-raised`.
    InkMuted,
    /// Citations, unknown-page links and disabled labels on `field`, `plate` and `plate-raised`. New: it replaces `palette::DIM` text, which reads at 1.9:1.
    InkFaint,
    /// Selection, action, focus ring and section labels; text on `field`, `plate` and `plate-raised`. Play: `palette::GOLD`. Observer: `observer_theme::YELLOW`. Gold means act or selected, never decoration.
    Gold,
    /// Text and icons on a `gold` fill: the inverse-video selection bar and the one primary key.
    OnGold,
    /// Critical frames, rules, icons and display text of 24px and larger on `field` and `plate`. Play value reads at 3.3:1 on `plate`: never small text. Play: `palette::CRIMSON`. Observer: `observer_theme::RED`.
    Crimson,
    /// Small crimson text (a critical value, a warning line) on `field`, `plate` and `plate-raised`. New: `observer_theme::RED` lightened one step so it reads at 4.6:1 on `plate-raised`.
    CrimsonInk,
    /// Fill of a critical bar or tab that carries `ink` text. From the cover palette: `--luxe-arterial`.
    CrimsonDeep,
    /// Living labour time, in hours. Bone. Shown beside money, never converted into it.
    StreamHours,
    /// Hours stored in goods. Marks and bars only.
    StreamGoods,
    /// Money. It runs against the other two streams.
    StreamMoney,
    /// Evidence chip Observed, always with the code OB. Text and mark on `plate`. `DESIGN_BIBLE` 9b green bright.
    EvObserved,
    /// Evidence chip Derived, always with the code DR. `observer_theme::BLUE`.
    EvDerived,
    /// Evidence chip Calibrated, always with the code CA. `observer_theme::COPPER`.
    EvCalibrated,
    /// Evidence chip Designed, always with the code DS.
    EvDesigned,
    /// Flow arrows and map folds inside icons. Marks only: 3.4:1 on `plate`. Play: `palette::ROYAL`.
    Royal,
    /// Fill of the material-provenance mark. Marks only. `palette::GREEN_DARK`.
    GreenDark,
}

impl ColorToken {
    /// Every colour token of the design system in file order.
    pub const ALL: [Self; 29] = [
        Self::Field,
        Self::Plate,
        Self::PlateRaised,
        Self::PlateGlass,
        Self::Scrim,
        Self::Well,
        Self::Shadow,
        Self::Chrome1,
        Self::Chrome2,
        Self::Chrome3,
        Self::Chrome4,
        Self::OnChrome,
        Self::Ink,
        Self::InkMuted,
        Self::InkFaint,
        Self::Gold,
        Self::OnGold,
        Self::Crimson,
        Self::CrimsonInk,
        Self::CrimsonDeep,
        Self::StreamHours,
        Self::StreamGoods,
        Self::StreamMoney,
        Self::EvObserved,
        Self::EvDerived,
        Self::EvCalibrated,
        Self::EvDesigned,
        Self::Royal,
        Self::GreenDark,
    ];

    /// The token's name in the design system.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Field => "field",
            Self::Plate => "plate",
            Self::PlateRaised => "plate-raised",
            Self::PlateGlass => "plate-glass",
            Self::Scrim => "scrim",
            Self::Well => "well",
            Self::Shadow => "shadow",
            Self::Chrome1 => "chrome-1",
            Self::Chrome2 => "chrome-2",
            Self::Chrome3 => "chrome-3",
            Self::Chrome4 => "chrome-4",
            Self::OnChrome => "on-chrome",
            Self::Ink => "ink",
            Self::InkMuted => "ink-muted",
            Self::InkFaint => "ink-faint",
            Self::Gold => "gold",
            Self::OnGold => "on-gold",
            Self::Crimson => "crimson",
            Self::CrimsonInk => "crimson-ink",
            Self::CrimsonDeep => "crimson-deep",
            Self::StreamHours => "stream-hours",
            Self::StreamGoods => "stream-goods",
            Self::StreamMoney => "stream-money",
            Self::EvObserved => "ev-observed",
            Self::EvDerived => "ev-derived",
            Self::EvCalibrated => "ev-calibrated",
            Self::EvDesigned => "ev-designed",
            Self::Royal => "royal",
            Self::GreenDark => "green-dark",
        }
    }

    /// The token's colour in a theme as red, green, blue and alpha bytes.
    #[must_use]
    pub const fn rgba(self, theme: ThemeId) -> [u8; 4] {
        let (play, observer) = match self {
            Self::Field | Self::Well => ([26, 0, 0, 255], [17, 21, 27, 255]),
            Self::Plate => ([32, 32, 32, 255], [32, 41, 50, 255]),
            Self::PlateRaised => ([43, 43, 43, 255], [44, 56, 68, 255]),
            Self::PlateGlass => ([26, 0, 0, 237], [17, 21, 27, 237]),
            Self::Scrim => ([26, 0, 0, 214], [17, 21, 27, 214]),
            Self::Shadow => ([0, 0, 0, 255], [0, 0, 0, 255]),
            Self::Chrome1 | Self::Ink | Self::StreamHours => {
                ([232, 232, 232, 255], [241, 234, 217, 255])
            }
            Self::Chrome2 | Self::InkMuted | Self::EvDesigned => {
                ([192, 192, 192, 255], [186, 194, 200, 255])
            }
            Self::Chrome3 => ([138, 138, 138, 255], [127, 139, 151, 255]),
            Self::Chrome4 => ([64, 64, 64, 255], [70, 82, 94, 255]),
            Self::OnChrome | Self::OnGold => ([0, 0, 0, 255], [17, 21, 27, 255]),
            Self::InkFaint => ([150, 150, 150, 255], [152, 163, 174, 255]),
            Self::Gold | Self::StreamMoney => ([255, 215, 0, 255], [216, 189, 99, 255]),
            Self::Crimson | Self::StreamGoods => ([220, 20, 60, 255], [241, 91, 76, 255]),
            Self::CrimsonInk => ([243, 102, 90, 255], [246, 133, 122, 255]),
            Self::CrimsonDeep => ([139, 10, 26, 255], [139, 10, 26, 255]),
            Self::EvObserved => ([50, 205, 50, 255], [50, 205, 50, 255]),
            Self::EvDerived => ([84, 188, 212, 255], [84, 188, 212, 255]),
            Self::EvCalibrated => ([234, 161, 108, 255], [234, 161, 108, 255]),
            Self::Royal => ([65, 105, 225, 255], [84, 188, 212, 255]),
            Self::GreenDark => ([34, 139, 34, 255], [34, 139, 34, 255]),
        };
        match theme {
            ThemeId::Play => play,
            ThemeId::Observer => observer,
        }
    }
}

/// Gap between gauge cells; press travel of a key.
pub const SPACE_2: f32 = 2.0;

/// Chip padding (vertical); gap between an icon and its label.
pub const SPACE_4: f32 = 4.0;

/// Gap between chips in a wrap row.
pub const SPACE_6: f32 = 6.0;

/// Row padding; gap between rows. The client's most used step.
pub const SPACE_8: f32 = 8.0;

/// Gap between zones inside a card.
pub const SPACE_12: f32 = 12.0;

/// Card and plate padding.
pub const SPACE_16: f32 = 16.0;

/// Gap between cards; inset of a docked plate from the window edge.
pub const SPACE_24: f32 = 24.0;

/// Gap between page regions. New in this system.
pub const SPACE_32: f32 = 32.0;

/// Dialog inset from the window edge; gap between the two halves of a title screen.
pub const SPACE_48: f32 = 48.0;

/// Height of the HUD bar, the one chrome bar across the top of every in-game window.
pub const SIZE_HUD: f32 = 48.0;

/// Height of the context strip under the HUD bar: where you are in this workspace, and its own mode keys.
pub const SIZE_STRIP: f32 = 32.0;

/// Width of a left rail: contents, the dossier list, saved lists.
pub const SIZE_RAIL: f32 = 240.0;

/// Width of a right rail: inspector, readings, history.
pub const SIZE_INSPECTOR: f32 = 360.0;

/// Width of a dialog's plate.
pub const SIZE_DIALOG: f32 = 360.0;

/// Height of a text field and of a readout window in a chrome bar.
pub const SIZE_CONTROL: f32 = 32.0;

/// Side of a checkbox and of a radio mark; also the default icon size.
pub const SIZE_CHECK: f32 = 20.0;

/// Height of a key.
pub const SIZE_KEY: f32 = 36.0;

/// Height of a card's nameplate tab.
pub const SIZE_NAMEPLATE: f32 = 28.0;

/// Height of a plate's nameplate tab.
pub const SIZE_PLATE_NAMEPLATE: f32 = 32.0;

/// Least width of a card on a page.
pub const SIZE_CARD_MIN: f32 = 320.0;

/// Cut corner of chips, keys and tabs.
pub const CUT_SM: f32 = 6.0;

/// Cut corner of cards and wells.
pub const CUT_MD: f32 = 10.0;

/// Cut corner of plates, dialogs and the HUD bar.
pub const CUT_LG: f32 = 16.0;

/// Rules, row dividers and well lines.
pub const STROKE_HAIR: f32 = 1.0;

/// Bevel borders of plates, cards and keys.
pub const STROKE_FRAME: f32 = 2.0;

/// Selected and critical frames, and the focus ring. The frame atlas draws its frames at this weight.
pub const STROKE_HEAVY: f32 = 4.0;

/// Keys, chips and tabs at rest. Pressed: no shadow, and the key moves 2px down and right.
pub const SHADOW_KEY: f32 = 4.0;

/// Cards on a page.
pub const SHADOW_CARD: f32 = 6.0;

/// Plates, dialogs and menus. `DESIGN_BIBLE` 9b: a hard offset shadow, zero blur.
pub const SHADOW_PLATE: f32 = 8.0;

/// A font family of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFamily {
    /// The condensed display face.
    Display,
    /// The body face.
    Body,
    /// The script face.
    Script,
}

/// The measurements of a type style, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TypeSpec {
    /// The font family.
    pub family: FontFamily,
    /// The font size.
    pub size: f32,
    /// The line height.
    pub line_height: f32,
    /// The font weight.
    pub weight: u16,
    /// The extra space between letters, already multiplied by the size.
    pub letter_spacing: f32,
}

/// A type style of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeStyle {
    /// The subject name on a wiki page masthead. One per page.
    WikiTitle,
    /// The headline number of a card or the HUD period counter.
    Readout,
    /// The name of the game on the title screen, once. The client sets it at 108px in the display face.
    GameTitle,
    /// Card and dialog titles. The dossier card sets its title at this size.
    CardHeading,
    /// Numbers in signal rows and HUD readouts.
    ReadoutSm,
    /// The count at the right of a menu row.
    ReadoutXs,
    /// Upper-case labels on chrome bars, tabs and keys.
    Nameplate,
    /// Upper-case section labels and field labels. Replaces the dossier card's hand-spaced S I G N A L S.
    HudLabel,
    /// Card prose and dialog text.
    Body,
    /// The one emphasised phrase in a line of body text.
    BodyStrong,
    /// Signal rows, table cells, menu items. The client's most used size.
    BodySm,
    /// The selected row of a menu list.
    BodySmStrong,
    /// The line under the game title, upper case. The client sets it at 21px in the body face; the tracking is new in this system.
    GameSubtitle,
    /// The decision question under a title; help text.
    Caption,
    /// Citations, key hints, evidence codes.
    Micro,
    /// The production signature on the title screen and credits only. Never inside a wiki page.
    Signature,
}

impl TypeStyle {
    /// Every type style of the design system in file order.
    pub const ALL: [Self; 16] = [
        Self::WikiTitle,
        Self::Readout,
        Self::GameTitle,
        Self::CardHeading,
        Self::ReadoutSm,
        Self::ReadoutXs,
        Self::Nameplate,
        Self::HudLabel,
        Self::Body,
        Self::BodyStrong,
        Self::BodySm,
        Self::BodySmStrong,
        Self::GameSubtitle,
        Self::Caption,
        Self::Micro,
        Self::Signature,
    ];

    /// The token's name in the design system.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::WikiTitle => "wiki-title",
            Self::Readout => "readout",
            Self::GameTitle => "game-title",
            Self::CardHeading => "card-heading",
            Self::ReadoutSm => "readout-sm",
            Self::ReadoutXs => "readout-xs",
            Self::Nameplate => "nameplate",
            Self::HudLabel => "hud-label",
            Self::Body => "body",
            Self::BodyStrong => "body-strong",
            Self::BodySm => "body-sm",
            Self::BodySmStrong => "body-sm-strong",
            Self::GameSubtitle => "game-subtitle",
            Self::Caption => "caption",
            Self::Micro => "micro",
            Self::Signature => "signature",
        }
    }

    /// The measurements of the style.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one match arm for each type style of the design system"
    )]
    pub const fn spec(self) -> TypeSpec {
        match self {
            Self::WikiTitle => TypeSpec {
                family: FontFamily::Display,
                size: 40.0,
                line_height: 40.0,
                weight: 600,
                letter_spacing: 0.4,
            },
            Self::Readout => TypeSpec {
                family: FontFamily::Display,
                size: 32.0,
                line_height: 32.0,
                weight: 600,
                letter_spacing: 0.64,
            },
            Self::GameTitle => TypeSpec {
                family: FontFamily::Display,
                size: 108.0,
                line_height: 100.0,
                weight: 600,
                letter_spacing: 2.16,
            },
            Self::CardHeading => TypeSpec {
                family: FontFamily::Display,
                size: 24.0,
                line_height: 28.0,
                weight: 600,
                letter_spacing: 0.24,
            },
            Self::ReadoutSm => TypeSpec {
                family: FontFamily::Display,
                size: 20.0,
                line_height: 22.0,
                weight: 600,
                letter_spacing: 0.4,
            },
            Self::ReadoutXs => TypeSpec {
                family: FontFamily::Display,
                size: 15.0,
                line_height: 20.0,
                weight: 600,
                letter_spacing: 0.6,
            },
            Self::Nameplate => TypeSpec {
                family: FontFamily::Display,
                size: 15.0,
                line_height: 18.0,
                weight: 600,
                letter_spacing: 2.1,
            },
            Self::HudLabel => TypeSpec {
                family: FontFamily::Display,
                size: 12.0,
                line_height: 14.0,
                weight: 600,
                letter_spacing: 2.16,
            },
            Self::Body => TypeSpec {
                family: FontFamily::Body,
                size: 15.0,
                line_height: 22.0,
                weight: 400,
                letter_spacing: 0.0,
            },
            Self::BodyStrong => TypeSpec {
                family: FontFamily::Body,
                size: 15.0,
                line_height: 22.0,
                weight: 700,
                letter_spacing: 0.0,
            },
            Self::BodySm => TypeSpec {
                family: FontFamily::Body,
                size: 14.0,
                line_height: 20.0,
                weight: 400,
                letter_spacing: 0.0,
            },
            Self::BodySmStrong => TypeSpec {
                family: FontFamily::Body,
                size: 14.0,
                line_height: 20.0,
                weight: 700,
                letter_spacing: 0.0,
            },
            Self::GameSubtitle => TypeSpec {
                family: FontFamily::Body,
                size: 21.0,
                line_height: 28.0,
                weight: 400,
                letter_spacing: 3.78,
            },
            Self::Caption => TypeSpec {
                family: FontFamily::Body,
                size: 13.0,
                line_height: 18.0,
                weight: 400,
                letter_spacing: 0.0,
            },
            Self::Micro => TypeSpec {
                family: FontFamily::Body,
                size: 11.0,
                line_height: 14.0,
                weight: 600,
                letter_spacing: 0.88,
            },
            Self::Signature => TypeSpec {
                family: FontFamily::Script,
                size: 28.0,
                line_height: 32.0,
                weight: 400,
                letter_spacing: 0.0,
            },
        }
    }
}
