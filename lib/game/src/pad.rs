//! A controller as the player set it up (`client/src/input/gamepad.rs`): which in-game button each physical
//! button is, the eight entries of the wheel that holding Select opens, how the hotbar row shows, what the back
//! buttons and the D-pad do out in the field. The sticks are not remapped.
use crate::hotkey::{HOTKEY_TOTAL, PAD_SET_SLOTS};
use crate::keybinding::HotkeyAction;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The buttons that can be remapped, by Android's names for them (`KEYCODE_BUTTON_*`)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Start,
    Select,
}

impl PadButton {
    pub const ALL: [PadButton; 12] = [
        PadButton::A,
        PadButton::B,
        PadButton::X,
        PadButton::Y,
        PadButton::L1,
        PadButton::R1,
        PadButton::L2,
        PadButton::R2,
        PadButton::L3,
        PadButton::R3,
        PadButton::Start,
        PadButton::Select,
    ];

    fn index(self) -> usize {
        self as usize
    }

    /// The name printed on the button
    pub fn name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::X => "X",
            Self::Y => "Y",
            Self::L1 => "L1",
            Self::R1 => "R1",
            Self::L2 => "L2",
            Self::R2 => "R2",
            Self::L3 => "L3",
            Self::R3 => "R3",
            Self::Start => "Start",
            Self::Select => "Select",
        }
    }

    /// What the in-game button does, as the Controller page names it
    pub fn role(self) -> &'static str {
        match self {
            Self::A => "Act / OK",
            Self::B => "Right-click / Back",
            Self::X => "Attack",
            Self::Y => "Pick up / Talk",
            Self::L1 => "Hotbar left",
            Self::R1 => "Hotbar right",
            Self::L2 => "Turn left",
            Self::R2 => "Turn right",
            Self::L3 => "Sit / Stand",
            Self::R3 => "Camera reset",
            Self::Start => "Menu / Enter / Buy",
            Self::Select => "Modifier / Wheel",
        }
    }
}

/// A ready-made layout
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PadPreset {
    /// Every button is itself
    Standard,
    /// A and B, X and Y trade jobs: on a pad printed like Xbox's, the confirm button on the right as Nintendo has it.
    /// Where the buttons are drawn is [`PadPrint`]'s
    Nintendo,
}

impl PadPreset {
    pub const ALL: [PadPreset; 2] = [PadPreset::Standard, PadPreset::Nintendo];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            // not by its name: "Nintendo" is how a pad is printed
            Self::Nintendo => "Swapped",
        }
    }

    pub fn buttons(self) -> PadButtons {
        let mut buttons = PadButtons::default();
        if self == Self::Nintendo {
            buttons.assign(PadButton::B, PadButton::A);
            buttons.assign(PadButton::Y, PadButton::X);
        }
        buttons
    }
}

/// How the four face buttons are printed on the controller in hand. It only moves where one is drawn: what a button is
/// called and what it does stay
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PadPrint {
    /// X on top, Y left, A right, B at the bottom: most handhelds, the Retroid Pocket Nova too
    Nintendo,
    /// Y on top, X left, B right, A at the bottom
    Xbox,
}

impl Default for PadPrint {
    fn default() -> Self {
        if cfg!(target_os = "android") {
            Self::Nintendo
        } else {
            Self::Xbox
        }
    }
}

impl PadPrint {
    pub fn label(self) -> &'static str {
        match self {
            Self::Nintendo => "Nintendo",
            Self::Xbox => "Xbox",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Nintendo => Self::Xbox,
            Self::Xbox => Self::Nintendo,
        }
    }

    /// The buttons on the top, the left, the right and the bottom
    fn printed(self) -> [PadButton; 4] {
        use PadButton::{A, B, X, Y};
        match self {
            Self::Nintendo => [X, Y, A, B],
            Self::Xbox => [Y, X, B, A],
        }
    }

    /// Where the player finds the in-game Y, X, B and A (a hotbar group's order), right and down from the middle of
    /// the four: the place of the physical button each is on. One moved off the four takes a place left free
    pub fn places(self, buttons: &PadButtons) -> [(i8, i8); 4] {
        const PLACES: [(i8, i8); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
        let printed = self.printed();
        let own = [PadButton::Y, PadButton::X, PadButton::B, PadButton::A].map(|logical| {
            let physical = buttons.physical(logical);
            printed.iter().position(|&p| p == physical)
        });
        let mut free = (0..PLACES.len()).filter(|i| !own.contains(&Some(*i)));
        own.map(|at| PLACES[at.or_else(|| free.next()).unwrap_or(0)])
    }
}

/// Which in-game button each physical button is. Always one to one: a change swaps, so every in-game button
/// stays on some physical one and the menu can always be reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(
    from = "BTreeMap<PadButton, PadButton>",
    into = "BTreeMap<PadButton, PadButton>"
)]
pub struct PadButtons {
    /// Indexed by the physical button
    map: [PadButton; 12],
}

impl Default for PadButtons {
    fn default() -> Self {
        Self {
            map: PadButton::ALL,
        }
    }
}

impl PadButtons {
    /// The in-game button `physical` is
    pub fn logical(&self, physical: PadButton) -> PadButton {
        self.map[physical.index()]
    }

    /// The physical button that is `logical`
    pub fn physical(&self, logical: PadButton) -> PadButton {
        PadButton::ALL
            .into_iter()
            .find(|&p| self.logical(p) == logical)
            .unwrap_or(logical)
    }

    /// `physical` becomes `logical`; the button that was `logical` takes what `physical` was. False when
    /// `physical` already was `logical`
    pub fn assign(&mut self, physical: PadButton, logical: PadButton) -> bool {
        let displaced = self.logical(physical);
        if displaced == logical {
            return false;
        }
        let holder = self.physical(logical);
        self.map[physical.index()] = logical;
        self.map[holder.index()] = displaced;
        true
    }

    /// The preset this layout is, if any
    pub fn preset(&self) -> Option<PadPreset> {
        PadPreset::ALL.into_iter().find(|p| p.buttons() == *self)
    }

    fn is_one_to_one(&self) -> bool {
        PadButton::ALL
            .iter()
            .all(|b| self.map.iter().filter(|m| *m == b).count() == 1)
    }
}

/// Saved as `{"B": "A", "A": "B"}`, physical to in-game, only the buttons moved. A file that does not add up to
/// one to one is read as the standard layout, so a hand edit cannot take a button away.
impl From<BTreeMap<PadButton, PadButton>> for PadButtons {
    fn from(saved: BTreeMap<PadButton, PadButton>) -> Self {
        let mut buttons = Self::default();
        for (physical, logical) in saved {
            buttons.map[physical.index()] = logical;
        }
        if buttons.is_one_to_one() {
            buttons
        } else {
            Self::default()
        }
    }
}

impl From<PadButtons> for BTreeMap<PadButton, PadButton> {
    fn from(buttons: PadButtons) -> Self {
        PadButton::ALL
            .into_iter()
            .filter(|&p| buttons.logical(p) != p)
            .map(|p| (p, buttons.logical(p)))
            .collect()
    }
}

/// The wheel's sections, clockwise from the top
pub const WHEEL_SLOTS: usize = 8;

pub const WHEEL_DIRECTIONS: [&str; WHEEL_SLOTS] = [
    "Up",
    "Up-right",
    "Right",
    "Down-right",
    "Down",
    "Down-left",
    "Left",
    "Up-left",
];

/// What each of the wheel's sections opens
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PadWheel {
    pub slots: [Option<HotkeyAction>; WHEEL_SLOTS],
}

impl Default for PadWheel {
    fn default() -> Self {
        Self {
            slots: [
                Some(HotkeyAction::ToggleInventory),
                Some(HotkeyAction::ToggleEquipment),
                Some(HotkeyAction::ToggleSkillTree),
                Some(HotkeyAction::ToggleStatus),
                Some(HotkeyAction::ToggleQuest),
                Some(HotkeyAction::ToggleParty),
                Some(HotkeyAction::ToggleCommands),
                Some(HotkeyAction::ToggleWorldMap),
            ],
        }
    }
}

impl PadWheel {
    /// A section's entry, one step along the choices (`None`, then `HotkeyAction::ALL`); `forward` false goes
    /// back. Wraps round
    pub fn step(&mut self, slot: usize, forward: bool) {
        let choices = HotkeyAction::ALL.len() + 1;
        let at = match self.slots[slot] {
            None => 0,
            Some(a) => HotkeyAction::ALL
                .iter()
                .position(|&b| b == a)
                .map_or(0, |i| i + 1),
        };
        let next = if forward {
            (at + 1) % choices
        } else {
            (at + choices - 1) % choices
        };
        self.slots[slot] = next.checked_sub(1).map(|i| HotkeyAction::ALL[i]);
    }
}

/// The buttons with no job of their own: the two on the back of a handheld, and the D-pad while no window takes
/// its arrows
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum PadKey {
    M1,
    M2,
    Up,
    Down,
    Left,
    Right,
}

impl PadKey {
    pub const ALL: [PadKey; 6] = [
        PadKey::M1,
        PadKey::M2,
        PadKey::Up,
        PadKey::Down,
        PadKey::Left,
        PadKey::Right,
    ];

    /// As the Controller page names it
    pub fn name(self) -> &'static str {
        match self {
            Self::M1 => "M1",
            Self::M2 => "M2",
            Self::Up => "D-pad up",
            Self::Down => "D-pad down",
            Self::Left => "D-pad left",
            Self::Right => "D-pad right",
        }
    }
}

/// The chat lines a button can send (`Config::shortcut_commands`)
pub const PAD_CHAT_LINES: u8 = 10;

/// What a [`PadKey`] does
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum PadAction {
    Nothing,
    NextTarget,
    PreviousTarget,
    ClearTarget,
    /// As X
    Attack,
    /// As Y
    PickUp,
    ChatLine,
    Menu,
    /// The mouse cursor there or gone, as Select+R3
    ToggleCursor,
    /// From the classic camera to the third-person one and back
    SwitchCamera,
    /// As Select+X
    AutoFight,
    /// A slot of the hotbar, from 0
    Hotbar(u8),
    /// One of the player's chat lines, from 0
    Say(u8),
    Open(HotkeyAction),
}

impl PadAction {
    /// Every choice, in the picker's order
    pub fn all() -> impl Iterator<Item = PadAction> {
        [
            Self::Nothing,
            Self::NextTarget,
            Self::PreviousTarget,
            Self::ClearTarget,
            Self::Attack,
            Self::PickUp,
            Self::ChatLine,
            Self::Menu,
            Self::ToggleCursor,
            Self::SwitchCamera,
            Self::AutoFight,
        ]
        .into_iter()
        .chain((0..HOTKEY_TOTAL as u8).map(Self::Hotbar))
        .chain((0..PAD_CHAT_LINES).map(Self::Say))
        .chain(HotkeyAction::ALL.into_iter().map(Self::Open))
    }

    /// Where the picker's page keys stop: the first choice of each kind
    pub fn starts_group(self) -> bool {
        matches!(self, Self::Nothing | Self::Hotbar(0) | Self::Say(0))
            || self == Self::Open(HotkeyAction::ALL[0])
    }

    pub fn label(self) -> String {
        match self {
            Self::Nothing => "Nothing".into(),
            Self::NextTarget => "Next target".into(),
            Self::PreviousTarget => "Previous target".into(),
            Self::ClearTarget => "Clear target".into(),
            Self::Attack => "Attack".into(),
            Self::PickUp => "Pick up / Talk".into(),
            Self::ChatLine => "Type in chat".into(),
            Self::Menu => "Menu".into(),
            Self::ToggleCursor => "Mouse cursor".into(),
            Self::SwitchCamera => "Switch camera".into(),
            Self::AutoFight => "Auto-fight".into(),
            Self::Hotbar(slot) => {
                let slot = usize::from(slot);
                let at = slot % PAD_SET_SLOTS;
                let group = ["L1", "L1 R1", "R1"][at / 4];
                let face = ["Y", "X", "B", "A"][at % 4];
                match slot / PAD_SET_SLOTS {
                    0 => format!("Hotbar {} ({group} {face})", slot + 1),
                    set => format!("Hotbar {} (set {}: {group} {face})", slot + 1, set + 1),
                }
            }
            Self::Say(line) => format!("Chat line {}", line + 1),
            Self::Open(action) => action.menu_name().into(),
        }
    }

    /// The choice after (`forward`) or before this one, wrapping round
    pub fn step(self, forward: bool) -> Self {
        let choices: Vec<Self> = Self::all().collect();
        let n = choices.len();
        let at = choices.iter().position(|&a| a == self).unwrap_or(0);
        choices[if forward { at + 1 } else { at + n - 1 } % n]
    }
}

/// What each [`PadKey`] does. Saved as `{"M1": {"Hotbar": 4}}`, only the ones changed
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(
    from = "BTreeMap<PadKey, SavedAction>",
    into = "BTreeMap<PadKey, PadAction>"
)]
pub struct PadKeys {
    map: [PadAction; PadKey::ALL.len()],
}

impl Default for PadKeys {
    /// The mouse cursor and the camera under the fingers that never leave the back, the D-pad on the enemies
    fn default() -> Self {
        Self {
            map: [
                PadAction::ToggleCursor,
                PadAction::SwitchCamera,
                PadAction::Open(HotkeyAction::ToggleWorldMap),
                PadAction::Hotbar(1),
                PadAction::PreviousTarget,
                PadAction::NextTarget,
            ],
        }
    }
}

impl PadKeys {
    pub fn get(&self, key: PadKey) -> PadAction {
        self.map[key as usize]
    }

    pub fn set(&mut self, key: PadKey, action: PadAction) {
        self.map[key as usize] = action;
    }
}

/// An action as the file has it: one this build does not know (a later version's) must not take the whole config
/// with it
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedAction {
    Known(PadAction),
    Unknown(serde::de::IgnoredAny),
}

impl From<BTreeMap<PadKey, SavedAction>> for PadKeys {
    fn from(saved: BTreeMap<PadKey, SavedAction>) -> Self {
        let mut keys = Self::default();
        for (key, action) in saved {
            match action {
                SavedAction::Known(action) => keys.set(key, action),
                SavedAction::Unknown(_) => tracing::warn!(
                    "pad_keys: no such action for {}, using its default",
                    key.name()
                ),
            }
        }
        keys
    }
}

impl From<PadKeys> for BTreeMap<PadKey, PadAction> {
    fn from(keys: PadKeys) -> Self {
        let default = PadKeys::default();
        PadKey::ALL
            .into_iter()
            .filter(|&k| keys.get(k) != default.get(k))
            .map(|k| (k, keys.get(k)))
            .collect()
    }
}

/// What X does while no target is locked
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum PadAttack {
    /// Attacks the nearest enemy
    #[default]
    Attack,
    /// Locks the nearest enemy; the next press attacks it
    LockFirst,
}

impl PadAttack {
    pub fn label(self) -> &'static str {
        match self {
            Self::Attack => "Attack",
            Self::LockFirst => "Lock first",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Attack => Self::LockFirst,
            Self::LockFirst => Self::Attack,
        }
    }
}

/// How the controller fights
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PadCombat {
    pub x: PadAttack,
    /// A quick press of an offensive skill casts it on the locked target; held, it is aimed as without
    pub quick_cast: bool,
    /// Select+X, `/autofight` and the Auto fight action may turn auto fight on
    pub auto_fight: bool,
}

/// How the controller's hotbar row shows while no shoulder is held: the diamond a shoulder lifts always shows
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum PadHotbar {
    /// Always at full strength
    #[default]
    Always,
    /// Dimmed a few seconds after the last shoulder, Select or hotbar press; back on the next, or when a
    /// cooldown ends
    Fade,
    /// Hidden but for the set: only the diamond a shoulder lifts shows
    OnHold,
}

impl PadHotbar {
    pub const ALL: [Self; 3] = [Self::Always, Self::Fade, Self::OnHold];

    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::Fade => "Fade",
            Self::OnHold => "On hold",
        }
    }

    /// The next choice (`forward`) or the one before, wrapping round
    pub fn step(self, forward: bool) -> Self {
        let n = Self::ALL.len();
        let at = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        let next = if forward { at + 1 } else { at + n - 1 };
        Self::ALL[next % n]
    }
}

/// The section a stick points at, clockwise from the top; `y` is down, as the sticks report it. `None` near the
/// middle
pub fn wheel_slot(x: f32, y: f32) -> Option<usize> {
    if x * x + y * y < 0.5 * 0.5 {
        return None;
    }
    // 0 straight up, growing clockwise
    let angle = x.atan2(-y).rem_euclid(std::f32::consts::TAU);
    let step = std::f32::consts::TAU / WHEEL_SLOTS as f32;
    Some(((angle / step).round() as usize) % WHEEL_SLOTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigning_swaps_and_stays_one_to_one() {
        let mut buttons = PadButtons::default();
        assert!(buttons.assign(PadButton::B, PadButton::A));
        assert_eq!(buttons.logical(PadButton::B), PadButton::A);
        assert_eq!(buttons.logical(PadButton::A), PadButton::B);
        assert_eq!(buttons.physical(PadButton::A), PadButton::B);
        assert!(!buttons.assign(PadButton::B, PadButton::A));
        // a third button: Select takes A's job, B (which had it) gets Select's
        assert!(buttons.assign(PadButton::Select, PadButton::A));
        assert_eq!(buttons.logical(PadButton::Select), PadButton::A);
        assert_eq!(buttons.logical(PadButton::B), PadButton::Select);
        assert!(buttons.is_one_to_one());
    }

    #[test]
    fn presets_are_recognised() {
        assert_eq!(PadButtons::default().preset(), Some(PadPreset::Standard));
        let nintendo = PadPreset::Nintendo.buttons();
        assert_eq!(nintendo.logical(PadButton::A), PadButton::B);
        assert_eq!(nintendo.logical(PadButton::X), PadButton::Y);
        assert_eq!(nintendo.preset(), Some(PadPreset::Nintendo));
        let mut custom = nintendo;
        custom.assign(PadButton::L1, PadButton::R1);
        assert_eq!(custom.preset(), None);
    }

    #[test]
    fn a_face_button_is_drawn_where_it_is_printed() {
        const TOP: (i8, i8) = (0, -1);
        const LEFT: (i8, i8) = (-1, 0);
        const RIGHT: (i8, i8) = (1, 0);
        const BOTTOM: (i8, i8) = (0, 1);
        // the in-game Y, X, B, A
        let standard = PadButtons::default();
        let places = |print: PadPrint, buttons| print.places(buttons);
        assert_eq!(
            places(PadPrint::Xbox, &standard),
            [TOP, LEFT, RIGHT, BOTTOM]
        );
        assert_eq!(
            places(PadPrint::Nintendo, &standard),
            [LEFT, TOP, BOTTOM, RIGHT]
        );
        // swapped jobs: the in-game A is the button printed B, wherever that is
        let swapped = PadPreset::Nintendo.buttons();
        assert_eq!(places(PadPrint::Xbox, &swapped), [LEFT, TOP, BOTTOM, RIGHT]);
        assert_eq!(
            places(PadPrint::Nintendo, &swapped),
            [TOP, LEFT, RIGHT, BOTTOM]
        );
        // Y's job on L3: the place L3's left is free for it
        let mut moved = standard;
        moved.assign(PadButton::L3, PadButton::Y);
        assert_eq!(places(PadPrint::Xbox, &moved), [TOP, LEFT, RIGHT, BOTTOM]);
    }

    #[test]
    fn saved_layouts_list_the_moved_buttons_and_a_broken_one_is_standard() {
        let json = serde_json::to_string(&PadPreset::Nintendo.buttons()).unwrap();
        assert_eq!(json, r#"{"A":"B","B":"A","X":"Y","Y":"X"}"#);
        let back: PadButtons = serde_json::from_str(&json).unwrap();
        assert_eq!(back, PadPreset::Nintendo.buttons());
        let two_as: PadButtons = serde_json::from_str(r#"{"B":"A"}"#).unwrap();
        assert_eq!(two_as, PadButtons::default());
    }

    #[test]
    fn the_stick_picks_clockwise_from_the_top() {
        assert_eq!(wheel_slot(0.0, -1.0), Some(0));
        assert_eq!(wheel_slot(0.7, -0.7), Some(1));
        assert_eq!(wheel_slot(1.0, 0.0), Some(2));
        assert_eq!(wheel_slot(0.0, 1.0), Some(4));
        assert_eq!(wheel_slot(-1.0, 0.0), Some(6));
        assert_eq!(wheel_slot(-0.7, -0.7), Some(7));
        assert_eq!(wheel_slot(0.2, 0.1), None);
    }

    #[test]
    fn the_hotbar_display_steps_round() {
        assert_eq!(PadHotbar::Always.step(true), PadHotbar::Fade);
        assert_eq!(PadHotbar::OnHold.step(true), PadHotbar::Always);
        assert_eq!(PadHotbar::Always.step(false), PadHotbar::OnHold);
    }

    #[test]
    fn only_the_changed_keys_are_saved_and_the_rest_keep_their_default() {
        let mut keys = PadKeys::default();
        assert_eq!(serde_json::to_string(&keys).unwrap(), "{}");
        keys.set(PadKey::M1, PadAction::Hotbar(4));
        keys.set(PadKey::Up, PadAction::Nothing);
        keys.set(PadKey::Down, PadAction::Open(HotkeyAction::ToggleParty));
        let json = serde_json::to_string(&keys).unwrap();
        assert_eq!(
            json,
            r#"{"M1":{"Hotbar":4},"Up":"Nothing","Down":{"Open":"ToggleParty"}}"#
        );
        assert_eq!(serde_json::from_str::<PadKeys>(&json).unwrap(), keys);
        let one: PadKeys = serde_json::from_str(r#"{"M2":"Attack"}"#).unwrap();
        assert_eq!(one.get(PadKey::M2), PadAction::Attack);
        assert_eq!(one.get(PadKey::Left), PadAction::PreviousTarget);
    }

    #[test]
    fn the_back_buttons_have_the_cursor_and_the_camera() {
        assert_eq!(PadKeys::default().get(PadKey::M1), PadAction::ToggleCursor);
        assert_eq!(PadKeys::default().get(PadKey::M2), PadAction::SwitchCamera);
    }

    #[test]
    fn an_action_this_build_does_not_know_takes_its_default_alone() {
        let json = r#"{"M1":"FromALaterVersion","M2":{"Open":"NoSuchWindow"},"Up":{"Hotbar":900},"Down":"Menu"}"#;
        let keys: PadKeys = serde_json::from_str(json).unwrap();
        let mut wanted = PadKeys::default();
        wanted.set(PadKey::Down, PadAction::Menu);
        assert_eq!(keys, wanted);
    }

    #[test]
    fn a_keys_action_steps_through_every_choice_and_back() {
        let n = PadAction::all().count();
        let mut action = PadAction::Nothing;
        for _ in 0..n {
            assert_eq!(action.step(true).step(false), action);
            action = action.step(true);
        }
        assert_eq!(action, PadAction::Nothing);
        assert_eq!(PadAction::all().filter(|a| a.starts_group()).count(), 4);
    }

    #[test]
    fn a_hotbar_slot_is_named_by_the_buttons_that_reach_it() {
        assert_eq!(PadAction::Hotbar(0).label(), "Hotbar 1 (L1 Y)");
        assert_eq!(PadAction::Hotbar(7).label(), "Hotbar 8 (L1 R1 A)");
        assert_eq!(PadAction::Hotbar(35).label(), "Hotbar 36 (set 3: R1 A)");
    }

    #[test]
    fn combat_settings_missing_from_a_file_are_the_defaults() {
        let combat: PadCombat = serde_json::from_str(r#"{"quick_cast":true}"#).unwrap();
        assert_eq!(combat.x, PadAttack::Attack);
        assert!(combat.quick_cast);
    }

    #[test]
    fn a_wheel_entry_steps_through_none_and_every_action() {
        let mut wheel = PadWheel::default();
        wheel.slots[0] = None;
        wheel.step(0, true);
        assert_eq!(wheel.slots[0], Some(HotkeyAction::ALL[0]));
        wheel.step(0, false);
        assert_eq!(wheel.slots[0], None);
        wheel.step(0, false);
        assert_eq!(wheel.slots[0], HotkeyAction::ALL.last().copied());
    }
}
