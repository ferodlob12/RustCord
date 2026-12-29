//! Keys read system-wide (also while RustCord isn't the focused window):
//! Push-to-Talk's shortcut, the Toggle Mute / Toggle Deafen / Toggle
//! Screen Share / Toggle Streamer Mode keybinds, and the game overlay's
//! Toggle Overlay Lock while the overlay is over a game.
//! Windows only; elsewhere nothing is ever pressed.
//!
//! One small thread looks at the keys (GetAsyncKeyState, which only reads
//! them: every app still gets them, as with Discord's keybinds). While Push
//! to Talk is on it looks every 8 ms and tells the voice engine whether to
//! send; with only shortcuts to watch, every 20 ms. With nothing to watch,
//! it is parked until something is set.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

/// Whether Push-to-Talk mode is active (main PTT key or a custom PTT keybind).
static PTT_ENABLED: AtomicBool = AtomicBool::new(false);
/// The Push-to-Talk key (a Windows virtual-key code); 0 = none set.
static PTT_KEY: AtomicU32 = AtomicU32::new(0);
/// Held while the input mode changes, and while the key thread tells the
/// voice engine to send or not: so a send can't land after the switch back
/// to voice activity.
static PTT_MODE: Mutex<()> = Mutex::new(());
/// The key thread, once started (`None` if it couldn't start).
static WATCHER: OnceLock<Option<std::thread::Thread>> = OnceLock::new();

/// Custom Keybinds' actions (Discord's complete Custom Keybinds list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomAction {
    #[default]
    Unassigned,
    PushToTalk,
    PushToTalkPriority,
    PushToMute,
    VoiceActivityPriority,
    ToggleMute,
    ToggleDeafen,
    ToggleVad,
    ToggleStreamerMode,
    ToggleVoiceChat,
    ToggleCamera,
    ToggleOverlayLock,
    ActivateOverlayChat,
    ToggleScreenShare,
    TogglePauseStream,
    NavigateBack,
    NavigateForward,
    ToggleQuickSwitcher,
    SwitchVoiceChannel,
    Disconnect,
    OpenSoundboard,
    /// Kept for backwards compatibility with previously saved `voice.json` files.
    ToggleNoiseSuppression,
}

impl CustomAction {
    /// Selectable actions shown in the dropdown (in Discord's exact order).
    pub const SELECTABLE: [CustomAction; 20] = [
        CustomAction::PushToTalk,
        CustomAction::PushToTalkPriority,
        CustomAction::PushToMute,
        CustomAction::VoiceActivityPriority,
        CustomAction::ToggleMute,
        CustomAction::ToggleDeafen,
        CustomAction::ToggleVad,
        CustomAction::ToggleStreamerMode,
        CustomAction::ToggleVoiceChat,
        CustomAction::ToggleCamera,
        CustomAction::ToggleOverlayLock,
        CustomAction::ActivateOverlayChat,
        CustomAction::ToggleScreenShare,
        CustomAction::TogglePauseStream,
        CustomAction::NavigateBack,
        CustomAction::NavigateForward,
        CustomAction::ToggleQuickSwitcher,
        CustomAction::SwitchVoiceChannel,
        CustomAction::Disconnect,
        CustomAction::OpenSoundboard,
    ];

    pub fn is_hold(self) -> bool {
        matches!(self, Self::PushToTalk | Self::PushToTalkPriority | Self::PushToMute)
    }

    pub fn label(self) -> &'static str {
        match self {
            CustomAction::Unassigned => "Unassigned",
            CustomAction::PushToTalk => "Push to Talk (Normal)",
            CustomAction::PushToTalkPriority => "Push to Talk (Priority)",
            CustomAction::PushToMute => "Push to Mute",
            CustomAction::VoiceActivityPriority => "Voice Activity Priority",
            CustomAction::ToggleMute => "Toggle Mute",
            CustomAction::ToggleDeafen => "Toggle Deafen",
            CustomAction::ToggleVad => "Toggle VAD",
            CustomAction::ToggleStreamerMode => "Toggle Streamer Mode",
            CustomAction::ToggleVoiceChat => "Toggle Voice Text Chat",
            CustomAction::ToggleCamera => "Toggle Video",
            CustomAction::ToggleOverlayLock => "Toggle Overlay Lock",
            CustomAction::ActivateOverlayChat => "Activate Overlay Chat",
            CustomAction::ToggleScreenShare => "Toggle Screen Share",
            CustomAction::TogglePauseStream => "Pause / Resume Stream",
            CustomAction::NavigateBack => "Navigate Back",
            CustomAction::NavigateForward => "Navigate Forward",
            CustomAction::ToggleQuickSwitcher => "Toggle QuickSwitcher",
            CustomAction::SwitchVoiceChannel => "Switch Voice Channel",
            CustomAction::Disconnect => "Disconnect from Voice Channel",
            CustomAction::OpenSoundboard => "Open Soundboard",
            CustomAction::ToggleNoiseSuppression => "Toggle Noise Suppression",
        }
    }

    pub fn description(self) -> Option<&'static str> {
        match self {
            CustomAction::ToggleScreenShare => Some("Toggle to start/stop streaming in your current voice channel. Streams can only be started with this keybind if RustCord recognizes the game you are currently playing (Settings → Experimental → Detect Running Games)."),
            CustomAction::ToggleStreamerMode => Some("Toggle to enable/disable Streamer Mode."),
            CustomAction::TogglePauseStream => Some("Pause or resume your active Go Live screen share (stops capture encoding and stream audio)."),
            _ => None,
        }
    }
}

/// A user-configured global keybind saved in `voice.json`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct CustomKeybind {
    pub id: u64,
    pub action: CustomAction,
    pub key: u32,
    pub mods: u32,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<u64>,
}

impl Default for CustomKeybind {
    fn default() -> Self {
        Self { id: 0, action: CustomAction::Unassigned, key: 0, mods: 0, enabled: true, channel_id: None }
    }
}

impl CustomKeybind {
    pub fn combo(&self) -> Option<(u32, u32)> {
        (self.key != 0).then_some((self.key, self.mods))
    }
}

/// An active custom keybind handed to the watcher thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WatchedBind {
    pub id: u64,
    pub action: CustomAction,
    pub key: u32,
    pub mods: u32,
    pub channel_id: Option<u64>,
}

/// A custom keybind press queued for the main UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FiredKeybind {
    pub id: u64,
    pub action: CustomAction,
    pub key: u32,
    pub mods: u32,
    pub channel_id: Option<u64>,
}

/// Dynamic custom keybinds watched by the key thread.
static WATCHED: RwLock<Vec<WatchedBind>> = RwLock::new(Vec::new());
/// Bumped whenever [`WATCHED`] changes so the watcher thread reloads its list.
static WATCH_GEN: AtomicU64 = AtomicU64::new(0);
/// The game overlay's lock shortcut, packed as `(key & 0xffff) | mods << 16`;
/// set only while the overlay is over a game (`overlay/win.rs`).
static OVERLAY_LOCK_KEY: AtomicU32 = AtomicU32::new(0);
/// Custom keybinds pressed since RustCord's frame last looked.
static FIRED: Mutex<Vec<FiredKeybind>> = Mutex::new(Vec::new());
/// Maximum queued custom keybind events before dropping the oldest.
const MAX_FIRED: usize = 32;
/// Push to Talk went on (`true`) or off since RustCord's frame last looked,
/// in order and when, for Discord's PTT Activate / PTT Deactivate sounds.
static PTT_EDGES: Mutex<Vec<(bool, Instant)>> = Mutex::new(Vec::new());
/// Push to Mute went on (`true`) or off since RustCord's frame last looked.
/// Kept in full (capped at 8) so the UI and Discord voice state never desync
/// even if the window didn't paint for more than `EDGE_STALE`.
static PTM_EDGES: Mutex<Vec<bool>> = Mutex::new(Vec::new());
/// Whether Settings is currently recording a keybind (pauses hold actions).
static RECORDING: AtomicBool = AtomicBool::new(false);
/// An edge older than this when the frame looks is dropped: a window that
/// drew no frames for a while mustn't play sounds from back then.
const EDGE_STALE: Duration = Duration::from_millis(300);
/// RustCord's window, woken when a toggle keybind is pressed.
static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

/// Pause or resume hold keybinds while Settings records a shortcut.
pub fn set_recording(on: bool) {
    RECORDING.store(on, Ordering::Release);
}

/// Push to Mute transitions since the last call, in order (`true`: muted, `false`: unmuted).
pub fn take_push_to_mute_changes() -> Vec<bool> {
    std::mem::take(&mut *PTM_EDGES.lock().unwrap_or_else(|e| e.into_inner()))
}

fn push_ptm_edge(on: bool) {
    let mut edges = PTM_EDGES.lock().unwrap_or_else(|e| e.into_inner());
    if edges.len() >= 8 {
        edges.remove(0);
    }
    edges.push(on);
    drop(edges);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// Lets a toggle keybind wake RustCord's window (called once at start).
pub fn install(ctx: &eframe::egui::Context) {
    let _ = CTX.set(ctx.clone());
}

/// Custom keybinds pressed since the last call, in order.
pub fn take_fired() -> Vec<FiredKeybind> {
    std::mem::take(&mut *FIRED.lock().unwrap_or_else(|e| e.into_inner()))
}

fn push_fired(ev: FiredKeybind) {
    let mut queue = FIRED.lock().unwrap_or_else(|e| e.into_inner());
    if queue.len() >= MAX_FIRED {
        queue.remove(0);
    }
    queue.push(ev);
    drop(queue);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// Push to Talk's changes since the last call, in order: `true` it went
/// on, `false` off (only recent ones).
pub fn take_push_to_talk_changes() -> Vec<bool> {
    let edges = std::mem::take(&mut *PTT_EDGES.lock().unwrap_or_else(|e| e.into_inner()));
    edges.into_iter().filter(|(_, at)| at.elapsed() < EDGE_STALE).map(|(on, _)| on).collect()
}

fn push_edge(on: bool) {
    let mut edges = PTT_EDGES.lock().unwrap_or_else(|e| e.into_inner());
    // (Only the last few: nobody looked for a while.)
    if edges.len() >= 8 {
        edges.remove(0);
    }
    edges.push((on, Instant::now()));
    drop(edges);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// System → Custom Keybinds: replace the active watched custom keybinds.
/// Cheap when nothing changed (it's called with every settings change).
#[cfg(windows)]
pub fn set_custom_keybinds(binds: Vec<WatchedBind>) {
    let has_any = !binds.is_empty();
    let changed = {
        let mut guard = WATCHED.write().unwrap_or_else(|e| e.into_inner());
        if *guard == binds {
            false
        } else {
            *guard = binds;
            true
        }
    };
    if changed {
        WATCH_GEN.fetch_add(1, Ordering::AcqRel);
        if has_any {
            wake_watcher();
        }
    }
}

#[cfg(not(windows))]
pub fn set_custom_keybinds(_: Vec<WatchedBind>) {}

/// The game overlay's Toggle Overlay Lock, as (virtual key, `overlay::MOD_*`
/// bits), while the overlay is over a game; `None` stops watching it. A
/// press goes straight to the overlay's thread.
#[cfg(windows)]
pub fn set_overlay_lock_key(combo: Option<(u32, u32)>) {
    if OVERLAY_LOCK_KEY.swap(pack(combo), Ordering::AcqRel) != pack(combo) && combo.is_some() {
        wake_watcher();
    }
}

/// (Elsewhere the overlay takes its shortcut from the game itself.)
#[cfg(not(windows))]
pub fn set_overlay_lock_key(_: Option<(u32, u32)>) {}

#[cfg(windows)]
fn pack(combo: Option<(u32, u32)>) -> u32 {
    combo.map_or(0, |(key, mods)| (key & 0xffff) | mods << 16)
}

fn overlay_lock_combo() -> Option<(u32, u32)> {
    let v = OVERLAY_LOCK_KEY.load(Ordering::Acquire);
    (v != 0).then_some((v & 0xffff, v >> 16))
}

/// The modifiers held right now, as `overlay::MOD_*` bits (Alt, Ctrl, Shift).
#[cfg(windows)]
fn held_modifiers() -> u32 {
    use crate::overlay::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};
    [(0x12, MOD_ALT), (0x11, MOD_CONTROL), (0x10, MOD_SHIFT)].into_iter().filter(|(vk, _)| pressed(*vk)).fold(0, |m, (_, bit)| m | bit)
}

#[cfg(not(windows))]
fn held_modifiers() -> u32 {
    0
}

/// How long you keep sending after letting go (Discord's default release delay).
const RELEASE_MS: u64 = 20;
/// How often the keys are looked at: with Push to Talk on, and with only a
/// toggle keybind set (a key press lasts far longer).
const PTT_POLL: Duration = Duration::from_millis(8);
const TOGGLE_POLL: Duration = Duration::from_millis(20);

#[cfg(windows)]
pub fn pressed(vk: u32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    vk != 0 && unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0
}

#[cfg(not(windows))]
pub fn pressed(_: u32) -> bool {
    false
}

/// The keys and buttons that were down already when recording a shortcut
/// began, until they are let go: the Enter that clicked the record button, or
/// a key Windows takes for held (a stuck one, or one a tool or an odd
/// keyboard keeps down) is none you pressed for the shortcut.
#[derive(Clone, Copy, Debug, Default)]
pub struct Before(Option<[u64; 4]>);

impl Before {
    /// Look again: `now` is what is down ([`others_down`]).
    fn look(&mut self, now: [u64; 4]) {
        self.0.get_or_insert(now).iter_mut().zip(now).for_each(|(b, n)| *b &= n);
    }

    fn has(&self, vk: u32) -> bool {
        self.0.is_some_and(|b| b[(vk as usize / 64) & 3] & (1 << (vk % 64)) != 0)
    }
}

/// A key or extra mouse button pressed since recording began (for recording
/// a shortcut). The left and right mouse buttons don't count: they're how
/// you click the button that records.
pub fn any_pressed(before: &mut Before) -> Option<u32> {
    before.look(others_down(0));
    // 4 middle button, 5/6 side buttons, 8.. keyboard. The generic Shift /
    // Ctrl / Alt codes (0x10–0x12) are skipped for their left/right ones.
    (4..=254u32).filter(|vk| !matches!(vk, 7 | 0x10..=0x12) && !before.has(*vk)).find(|vk| pressed(*vk))
}

/// Whether a key on its own types or edits text: a toggle shortcut on one
/// stays quiet while you write in RustCord, and Settings says that it
/// answers whenever the key is typed elsewhere.
pub fn types_text(vk: u32) -> bool {
    matches!(vk, 0x08 | 0x09 | 0x0d | 0x20..=0x28 | 0x2e | 0x30..=0x5a | 0x60..=0x6f | 0xba..=0xc0 | 0xdb..=0xdf | 0xe2)
}

/// The middle mouse button's code.
pub const MIDDLE_BUTTON: u32 = 4;

/// The middle and side mouse buttons' codes (Windows' VK_MBUTTON,
/// VK_XBUTTON1 "Mouse 4", VK_XBUTTON2 "Mouse 5").
const MOUSE_BUTTONS: [u32; 3] = [MIDDLE_BUTTON, MOUSE_BACK, MOUSE_FORWARD];

fn is_mouse_button(vk: u32) -> bool {
    MOUSE_BUTTONS.contains(&vk)
}

/// Left/Right Shift, Ctrl and Alt (Windows' VK_LSHIFT to VK_RMENU), which a
/// toggle shortcut may be on its own.
fn is_modifier_key(vk: u32) -> bool {
    (0xa0..=0xa5).contains(&vk)
}

/// The one left or right Shift, Ctrl or Alt pressed since recording began (for
/// recording it as a shortcut on its own): `Some(0)` while more than one is.
#[cfg(windows)]
pub fn modifier_key_down(before: &Before) -> Option<u32> {
    // AltGr is Right Alt with a Left Ctrl that Windows adds.
    let right_alt = pressed(0xa5);
    let mut down = (0xa0..=0xa5u32).filter(|vk| pressed(*vk) && !before.has(*vk) && !(right_alt && *vk == 0xa2));
    let first = down.next()?;
    Some(if down.next().is_some() { 0 } else { first })
}

/// The keys and buttons down right now besides `key` (a Shift, Ctrl or Alt
/// shortcut on its own; 0: none), as 256 bits.
fn others_down(key: u32) -> [u64; 4] {
    let mut bits = [0u64; 4];
    for vk in 1..=254u32 {
        // (The generic Shift / Ctrl / Alt codes go down with `key`, and
        // AltGr's Left Ctrl with Right Alt.)
        if vk == key || matches!(vk, 7 | 0x10..=0x12) || (key == 0xa5 && vk == 0xa2) {
            continue;
        }
        if pressed(vk) {
            bits[vk as usize / 64] |= 1 << (vk % 64);
        }
    }
    bits
}

/// Mouse buttons held with a shortcut's mouse button, as modifier bits past
/// `overlay::MOD_*` (Alt, Ctrl, Shift): Mouse 4 + Mouse 5 is Mouse 5 with
/// [`MOD_MOUSE4`]. The highest button is always the key, so the order they
/// are pressed in doesn't matter.
pub const MOD_MIDDLE: u32 = 0x10;
pub const MOD_MOUSE4: u32 = 0x20;
pub const MOD_MOUSE5: u32 = 0x40;
const MOUSE_MODS: u32 = MOD_MIDDLE | MOD_MOUSE4 | MOD_MOUSE5;

/// A mouse button's modifier bit (0 for anything else).
fn button_bit(vk: u32) -> u32 {
    match vk {
        MIDDLE_BUTTON => MOD_MIDDLE,
        5 => MOD_MOUSE4,
        6 => MOD_MOUSE5,
        _ => 0,
    }
}

/// Whether pressing a shortcut takes pressing `vk`: its key, or one of the
/// mouse buttons held with it.
pub fn combo_uses((key, mods): (u32, u32), vk: u32) -> bool {
    vk != 0 && (key == vk || mods & button_bit(vk) != 0)
}

/// Whether a custom keybind (System → Custom Keybinds) is this key with
/// exactly these `overlay::MOD_*` modifiers. RustCord's own shortcut on it
/// then stays quiet: both would answer the one press.
pub fn is_toggle(vk: u32, mods: u32) -> bool {
    if vk == 0 {
        return false;
    }
    let guard = WATCHED.read().unwrap_or_else(|e| e.into_inner());
    guard.iter().any(|b| b.key == vk && b.mods == mods)
}

/// The mouse buttons of a shortcut, its key's and the ones held with it, as bits.
/// (Toggle shortcuts are recorded on Windows only.)
#[cfg(any(windows, test))]
fn buttons((key, mods): (u32, u32)) -> u32 {
    button_bit(key) | mods & MOUSE_MODS
}

/// The mouse buttons down, as a shortcut with `keyboard` modifiers: the
/// highest one is the key, the others modifiers.
#[cfg(any(windows, test))]
fn mouse_combo(down: impl Fn(u32) -> bool, keyboard: u32) -> Option<(u32, u32)> {
    MOUSE_BUTTONS.into_iter().filter(|vk| down(*vk)).fold(None, |combo, vk| Some((vk, combo.map_or(keyboard, |(key, mods)| mods | button_bit(key)))))
}

/// Recording a toggle shortcut, one look at what is pressed (`now`, from
/// [`toggle_combo_pressed`]): the shortcut once it is complete. Mouse
/// buttons are kept until they are all let go, so a second one can join the
/// first; `best` holds the most of them pressed together so far.
#[cfg(any(windows, test))]
pub fn record_step(best: &mut Option<(u32, u32)>, now: Option<(u32, u32)>) -> Option<(u32, u32)> {
    match now {
        Some(c) if is_mouse_button(c.0) => {
            if best.is_none_or(|b| buttons(c).count_ones() >= buttons(b).count_ones()) {
                *best = Some(c);
            }
            None
        }
        _ => best.take().or(now),
    }
}

/// A Toggle Mute / Toggle Deafen shortcut being pressed right now (for
/// recording it, through [`record_step`]), as (key, modifiers): any key with
/// or without Shift, Ctrl and Alt, as in Discord, or middle and side mouse
/// buttons. (Shift, Ctrl or Alt on its own is recorded when it's let go: see
/// [`modifier_key_down`].)
#[cfg(windows)]
pub fn toggle_combo_pressed(before: &mut Before) -> Option<(u32, u32)> {
    before.look(others_down(0));
    let fresh = |vk| pressed(vk) && !before.has(vk);
    mouse_combo(fresh, held_modifiers()).or_else(|| Some((crate::overlay::key_down(fresh)?, held_modifiers())))
}

/// Whether a press of one toggle shortcut would also set off the other: the
/// same key with the same modifiers, or mouse buttons that are all part of
/// the other's, either with the same Shift, Ctrl and Alt or with none (which
/// counts with any held).
#[cfg(any(windows, test))]
pub fn combos_overlap(a: (u32, u32), b: (u32, u32)) -> bool {
    let keyboard = |c: (u32, u32)| c.1 & !MOUSE_MODS;
    let fires = |x: (u32, u32), y: (u32, u32)| match buttons(x) {
        0 => x == y,
        bits => bits & buttons(y) == bits && (keyboard(x) == 0 || keyboard(x) == keyboard(y)),
    };
    fires(a, b) || fires(b, a)
}

/// What the key thread keeps about a watched shortcut between looks.
#[derive(Clone, Copy, Debug, Default)]
struct KeyState {
    /// Its key was down at the last look.
    down: bool,
    /// Shift, Ctrl or Alt shortcut on its own held with no other key
    /// pressed since it went down...
    alone: bool,
    /// ...and the other keys that were down already (keys held in a game,
    /// such as W, don't count as pressed with it).
    before: [u64; 4],
}

/// Whether `vk` is the Push-to-Talk key right now.
pub fn is_push_to_talk(vk: u32) -> bool {
    vk != 0 && PTT_KEY.load(Ordering::Acquire) == vk
}

/// Whether `vk` is the Push-to-Talk key or part of a custom keybind (its key
/// with any modifiers, or a mouse button held with it), so RustCord leaves
/// its own use of it alone.
pub fn is_bound(vk: u32) -> bool {
    if vk == 0 {
        return false;
    }
    if is_push_to_talk(vk) {
        return true;
    }
    let guard = WATCHED.read().unwrap_or_else(|e| e.into_inner());
    guard.iter().any(|b| combo_uses((b.key, b.mods), vk))
}

/// The side mouse buttons' codes: Mouse 4 (back) and Mouse 5 (forward).
pub const MOUSE_BACK: u32 = 5;
pub const MOUSE_FORWARD: u32 = 6;

/// What to call a key in the settings.
pub fn name(vk: u32) -> String {
    match vk {
        0 => crate::i18n::tr("None").into(),
        MIDDLE_BUTTON => crate::i18n::tr("Middle Mouse").into(),
        5 => crate::i18n::tr("Mouse 4").into(),
        6 => crate::i18n::tr("Mouse 5").into(),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0d => "Enter".into(),
        0x13 => "Pause".into(),
        0x14 => "Caps Lock".into(),
        0x1b => "Esc".into(),
        0x20 => crate::i18n::tr("Space").into(),
        0x21 => "Page Up".into(),
        0x22 => "Page Down".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2d => "Insert".into(),
        0x2e => "Delete".into(),
        0x30..=0x39 | 0x41..=0x5a => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x60..=0x69 => crate::i18n::trf("Numpad {n}", &[("n", &(vk - 0x60))]),
        0x6a => "Numpad *".into(),
        0x6b => "Numpad +".into(),
        0x6d => "Numpad -".into(),
        0x6e => "Numpad .".into(),
        0x6f => "Numpad /".into(),
        0x70..=0x87 => format!("F{}", vk - 0x6f),
        0x90 => "Num Lock".into(),
        0x91 => "Scroll Lock".into(),
        0xa0 => "Left Shift".into(),
        0xa1 => "Right Shift".into(),
        0xa2 => "Left Ctrl".into(),
        0xa3 => "Right Ctrl".into(),
        0xa4 => "Left Alt".into(),
        0xa5 => "Right Alt".into(),
        0xba => ";".into(),
        0xbb => "=".into(),
        0xbc => ",".into(),
        0xbd => "-".into(),
        0xbe => ".".into(),
        0xbf => "/".into(),
        0xc0 => "`".into(),
        0xdb => "[".into(),
        0xdc => "\\".into(),
        0xdd => "]".into(),
        0xde => "'".into(),
        other => crate::i18n::trf("Key {code}", &[("code", &format_args!("{other:#04x}"))]),
    }
}

/// Voice & Video → Input Mode: when `enabled` is true, sends your microphone
/// only while the main PTT key or a custom Push-to-Talk keybind is held;
/// `enabled = false` goes back to voice activity.
pub fn set_push_to_talk(enabled: bool, key: Option<u32>) {
    let key = key.filter(|k| *k != 0);
    let _mode = PTT_MODE.lock().unwrap_or_else(|e| e.into_inner());
    let was_enabled = PTT_ENABLED.swap(enabled, Ordering::AcqRel);
    let before_key = PTT_KEY.swap(if enabled { key.unwrap_or(0) } else { 0 }, Ordering::AcqRel);
    if !enabled {
        voice::set_push_to_talk(None);
        return;
    }
    if !was_enabled {
        voice::set_push_to_talk(Some(false));
        wake_watcher();
    } else if before_key != key.unwrap_or(0) && key.is_some() {
        wake_watcher();
    }
}

/// Whether a hold keybind (`combo`) is currently held down.
/// For keyboard modifiers `kb = mods & !MOUSE_MODS`: when `kb == 0`, returns
/// `true` regardless of other modifiers held (so a bare key, mouse button or
/// standalone modifier stays active while pressing other keys in a game);
/// otherwise requires all bits in `kb` to be held.
fn combo_held((key, mods): (u32, u32), key_down: impl Fn(u32) -> bool, modifiers: impl Fn() -> u32) -> bool {
    if key == 0 || !key_down(key) {
        return false;
    }
    if !MOUSE_BUTTONS.into_iter().all(|vk| mods & button_bit(vk) == 0 || key_down(vk)) {
        return false;
    }
    let kb = mods & !MOUSE_MODS;
    kb == 0 || (modifiers() & kb) == kb
}

/// Evaluate all hold keybinds in `binds`, returning `(ptt_normal, ptt_priority, ptm)`.
fn eval_holds(
    binds: &[WatchedBind],
    key_down: impl Fn(u32) -> bool,
    modifiers: impl Fn() -> u32,
) -> (bool, bool, bool) {
    let (mut ptt_normal, mut ptt_prio, mut ptm) = (false, false, false);
    for bind in binds {
        match bind.action {
            CustomAction::PushToTalk if combo_held((bind.key, bind.mods), &key_down, &modifiers) => {
                ptt_normal = true;
            }
            CustomAction::PushToTalkPriority if combo_held((bind.key, bind.mods), &key_down, &modifiers) => {
                ptt_prio = true;
            }
            CustomAction::PushToMute if combo_held((bind.key, bind.mods), &key_down, &modifiers) => {
                ptm = true;
            }
            _ => {}
        }
    }
    (ptt_normal, ptt_prio, ptm)
}

/// Starts the key thread the first time; wakes it if it is parked.
fn wake_watcher() {
    let watcher = WATCHER.get_or_init(|| match std::thread::Builder::new().name("rustcord-keys".into()).spawn(watch) {
        Ok(handle) => Some(handle.thread().clone()),
        Err(e) => {
            log::warn!("keys: couldn't start: {e}");
            None
        }
    });
    if let Some(thread) = watcher {
        thread.unpark();
    }
}

/// The key thread: Push to Talk / Push to Mute / Priority Speaker holds, and
/// custom keybinds pressed. A non-hold keybind counts once per press, when its
/// key goes down while exactly its modifiers are held (holding it doesn't repeat).
fn watch() {
    let mut released_at: Option<Instant> = None;
    let mut sending = false;
    let mut ptm_active = false;
    let mut prio_active = false;
    let mut local_gen: u64 = 0;
    let mut local_binds: Vec<WatchedBind> = Vec::new();
    let mut bind_states: Vec<KeyState> = Vec::new();
    let mut overlay_state = KeyState::default();
    let mut seen_overlay: Option<(u32, u32)> = None;
    loop {
        let ptt_enabled = PTT_ENABLED.load(Ordering::Acquire);
        let ptt_main = PTT_KEY.load(Ordering::Acquire);
        let gen = WATCH_GEN.load(Ordering::Acquire);
        if gen != local_gen {
            let next_binds = WATCHED.read().unwrap_or_else(|e| e.into_inner()).clone();
            // A shortcut just set (or changed) counts only once its key has been
            // let go: recording it ends while the key is still held.
            let next_states = next_binds
                .iter()
                .map(|nb| {
                    local_binds
                        .iter()
                        .zip(bind_states.iter())
                        .find(|(ob, _)| ob.id == nb.id && ob.key == nb.key && ob.mods == nb.mods)
                        .map(|(_, st)| *st)
                        .unwrap_or(KeyState { down: true, alone: false, before: [0; 4] })
                })
                .collect();
            local_binds = next_binds;
            bind_states = next_states;
            local_gen = gen;
        }
        let overlay_combo = overlay_lock_combo();
        if seen_overlay != overlay_combo {
            seen_overlay = overlay_combo;
            overlay_state = KeyState { down: true, alone: false, before: [0; 4] };
        }
        if !ptt_enabled && sending {
            // Push to Talk switched off while its key was held.
            sending = false;
            push_edge(false);
        }
        if !ptt_enabled && local_binds.is_empty() && overlay_combo.is_none() {
            if ptm_active {
                ptm_active = false;
                voice::set_push_to_mute(false);
                push_ptm_edge(false);
            }
            if prio_active {
                prio_active = false;
                voice::set_priority_hold(false);
            }
            released_at = None;
            overlay_state = KeyState::default();
            for st in &mut bind_states {
                *st = KeyState::default();
            }
            // (Unparked by set_push_to_talk / set_custom_keybinds /
            // set_overlay_lock_key; a wake-up with nothing set parks again.)
            std::thread::park();
            continue;
        }
        let has_hold = local_binds.iter().any(|b| b.action.is_hold());
        let recording = RECORDING.load(Ordering::Acquire);
        let (ptt_custom_normal, ptt_custom_prio, ptm_now) = if has_hold && !recording {
            eval_holds(&local_binds, pressed, held_modifiers)
        } else {
            (false, false, false)
        };
        if ptm_now != ptm_active {
            ptm_active = ptm_now;
            voice::set_push_to_mute(ptm_active);
            push_ptm_edge(ptm_active);
        }
        if ptt_custom_prio != prio_active {
            prio_active = ptt_custom_prio;
            voice::set_priority_hold(prio_active);
        }
        if ptt_enabled {
            let held = (ptt_main != 0 && pressed(ptt_main)) || ptt_custom_normal || ptt_custom_prio;
            let want = if held {
                released_at = None;
                true
            } else {
                let since = *released_at.get_or_insert_with(Instant::now);
                sending && since.elapsed() < Duration::from_millis(RELEASE_MS)
            };
            if want != sending {
                // (Checked again under the lock: the mode may have changed
                // while RustCord looked.)
                let _mode = PTT_MODE.lock().unwrap_or_else(|e| e.into_inner());
                if PTT_ENABLED.load(Ordering::Acquire) {
                    sending = want;
                    voice::set_push_to_talk(Some(sending));
                    push_edge(sending);
                }
            }
        }
        for (bind, state) in local_binds.iter().zip(bind_states.iter_mut()) {
            if bind.action.is_hold() {
                continue;
            }
            if eval_combo(Some((bind.key, bind.mods)), state, pressed, held_modifiers, others_down) {
                push_fired(FiredKeybind { id: bind.id, action: bind.action, key: bind.key, mods: bind.mods, channel_id: bind.channel_id });
            }
        }
        if eval_combo(overlay_combo, &mut overlay_state, pressed, held_modifiers, others_down) {
            #[cfg(windows)]
            crate::overlay::lock_key_pressed();
        }
        std::thread::sleep(if ptt_enabled || has_hold { PTT_POLL } else { TOGGLE_POLL });
    }
}

/// One look at a single watched shortcut: returns `true` when its key (and
/// mouse buttons) went down since the last look while exactly its modifiers
/// are held (a mouse button set on its own counts with any: Shift held to run
/// in a game mustn't stop it). Shift, Ctrl or Alt set on its own counts when
/// it's let go, if no other key or button went down meanwhile: so Alt+Tab,
/// Ctrl+C or a capital letter doesn't toggle. `state` keeps the key's state
/// between looks; `others` gives the other keys down ([`others_down`]).
fn eval_combo(
    combo: Option<(u32, u32)>,
    state: &mut KeyState,
    key_down: impl Fn(u32) -> bool,
    modifiers: impl Fn() -> u32,
    others: impl Fn(u32) -> [u64; 4],
) -> bool {
    match combo {
        Some((key, 0)) if is_modifier_key(key) => {
            if key_down(key) {
                let now = others(key);
                if !state.down {
                    state.alone = true;
                    state.before = now;
                } else {
                    // (A key let go and pressed again counts as pressed.)
                    if now.iter().zip(state.before.iter()).any(|(n, b)| n & !b != 0) {
                        state.alone = false;
                    }
                    state.before.iter_mut().zip(now).for_each(|(b, n)| *b &= n);
                }
                state.down = true;
                false
            } else {
                let fired = state.down && state.alone;
                state.down = false;
                state.alone = false;
                fired
            }
        }
        // (Mouse buttons held with it: all of them down too.)
        Some((key, mods)) if key_down(key) && MOUSE_BUTTONS.into_iter().all(|vk| mods & button_bit(vk) == 0 || key_down(vk)) => {
            let mods = mods & !MOUSE_MODS;
            let held_mods = |m: u32| m == mods || (mods == 0 && is_mouse_button(key));
            let fired = !state.down && held_mods(modifiers());
            state.down = true;
            fired
        }
        _ => {
            state.down = false;
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No other key down (for shortcuts that aren't Shift, Ctrl or Alt alone).
    fn none(_: u32) -> [u64; 4] {
        [0; 4]
    }

    fn fired_ids(
        binds: &[WatchedBind],
        states: &mut [KeyState],
        key_down: impl Fn(u32) -> bool,
        modifiers: impl Fn() -> u32,
        others: impl Fn(u32) -> [u64; 4],
    ) -> Vec<u64> {
        binds
            .iter()
            .zip(states.iter_mut())
            .filter_map(|(b, st)| eval_combo(Some((b.key, b.mods)), st, &key_down, &modifiers, &others).then_some(b.id))
            .collect()
    }

    #[test]
    fn a_toggle_counts_once_per_press_and_only_with_its_modifiers() {
        // Toggle Mute on Shift+M (0x4d).
        let mut st = KeyState::default();
        let mut look = |m: bool, mods: u32| eval_combo(Some((0x4d, 4)), &mut st, |vk| m && vk == 0x4d, || mods, none);
        assert!(look(true, 4));
        // Held down: no repeat.
        assert!(!look(true, 4));
        assert!(!look(false, 4));
        // M alone, or with Ctrl too, is just typing.
        assert!(!look(true, 0));
        assert!(!look(false, 0));
        assert!(!look(true, 4 | 2));
        // Shift pressed after M went down doesn't count either.
        assert!(!look(true, 4));
        assert!(!look(false, 0));
        assert!(look(true, 4));
    }

    #[test]
    fn a_mouse_button_on_its_own_toggles_with_any_modifier_held() {
        // Toggle Mute on Mouse 4, Toggle Deafen on Ctrl + Mouse 5.
        let mut mute = KeyState::default();
        let mut deafen = KeyState::default();
        assert!(eval_combo(Some((5, 0)), &mut mute, |vk| vk == 5, || 0, none));
        assert!(!eval_combo(Some((5, 0)), &mut mute, |_| false, || 0, none));
        // Shift held (running in a game): still toggles.
        assert!(eval_combo(Some((5, 0)), &mut mute, |vk| vk == 5, || 4, none));
        assert!(!eval_combo(Some((5, 0)), &mut mute, |_| false, || 0, none));
        // A combination with a mouse button still wants its modifiers.
        assert!(!eval_combo(Some((6, 2)), &mut deafen, |vk| vk == 6, || 0, none));
        assert!(!eval_combo(Some((6, 2)), &mut deafen, |_| false, || 0, none));
        assert!(eval_combo(Some((6, 2)), &mut deafen, |vk| vk == 6, || 2, none));
        assert!(is_mouse_button(5) && is_mouse_button(MIDDLE_BUTTON) && !is_mouse_button(0x4d));
    }

    #[test]
    fn two_mouse_buttons_together_toggle_once_in_either_order() {
        // Toggle Mute on Mouse 4 + Mouse 5 (#499).
        let mut st = KeyState::default();
        let mut look = |held: &[u32]| eval_combo(Some((6, MOD_MOUSE4)), &mut st, |vk| held.contains(&vk), || 0, none);
        // Either button on its own: nothing.
        assert!(!look(&[6]));
        assert!(look(&[5, 6]));
        assert!(!look(&[5, 6]), "held: no repeat");
        assert!(!look(&[]));
        assert!(!look(&[5]));
        assert!(look(&[5, 6]));
        assert!(!look(&[]));
        // With Shift held (running in a game), as for one button.
        assert!(eval_combo(Some((6, MOD_MOUSE4)), &mut st, |vk| vk == 5 || vk == 6, || 4, none));
    }

    #[test]
    fn more_than_four_custom_keybinds_and_multiple_binds_per_action_fire_independently() {
        let binds = [
            WatchedBind { id: 1, action: CustomAction::ToggleMute, key: 0x70, mods: 0, channel_id: None }, // F1
            WatchedBind { id: 2, action: CustomAction::ToggleMute, key: 0x71, mods: 0, channel_id: None }, // F2 (duplicate action)
            WatchedBind { id: 3, action: CustomAction::ToggleDeafen, key: 0x72, mods: 0, channel_id: None }, // F3
            WatchedBind { id: 4, action: CustomAction::ToggleScreenShare, key: 0x73, mods: 0, channel_id: None }, // F4
            WatchedBind { id: 5, action: CustomAction::ToggleStreamerMode, key: 0x74, mods: 0, channel_id: None }, // F5
            WatchedBind { id: 6, action: CustomAction::Disconnect, key: 0x75, mods: 0, channel_id: None }, // F6
        ];
        let mut states = vec![KeyState::default(); binds.len()];
        assert_eq!(fired_ids(&binds, &mut states, |vk| vk == 0x71, || 0, none), vec![2]);
        assert_eq!(fired_ids(&binds, &mut states, |_| false, || 0, none), Vec::<u64>::new());
        assert_eq!(fired_ids(&binds, &mut states, |vk| vk == 0x70, || 0, none), vec![1]);
        assert_eq!(fired_ids(&binds, &mut states, |_| false, || 0, none), Vec::<u64>::new());
        assert_eq!(fired_ids(&binds, &mut states, |vk| vk == 0x75, || 0, none), vec![6]);
        assert_eq!(fired_ids(&binds, &mut states, |vk| vk == 0x75, || 0, none), Vec::<u64>::new());
    }

    #[test]
    fn a_key_held_before_recording_counts_once_it_was_let_go() {
        let bits = |keys: &[u32]| keys.iter().fold([0u64; 4], |mut b, vk| {
            b[*vk as usize / 64] |= 1 << (vk % 64);
            b
        });
        let mut before = Before::default();
        assert!(!before.has(0x0d));
        // Enter clicked the button; 0xe8 is one a tool keeps down.
        before.look(bits(&[0x0d, 0xe8]));
        assert!(before.has(0x0d) && before.has(0xe8) && !before.has(0x56));
        before.look(bits(&[0xe8, 0x56]));
        assert!(!before.has(0x0d) && before.has(0xe8) && !before.has(0x56));
        before.look(bits(&[0x0d]));
        assert!(!before.has(0x0d) && !before.has(0xe8));
        assert!(types_text(0x4d) && types_text(0x20) && !types_text(0x70) && !types_text(0x13) && !types_text(5));
    }

    #[test]
    fn recording_keeps_every_mouse_button_pressed_until_they_are_let_go() {
        let mut best = None;
        // Mouse 5, then Mouse 4 too, then Mouse 5 let go first.
        assert_eq!(record_step(&mut best, Some((6, 0))), None);
        assert_eq!(record_step(&mut best, Some((6, MOD_MOUSE4))), None);
        assert_eq!(record_step(&mut best, Some((5, 0))), None);
        assert_eq!(record_step(&mut best, None), Some((6, MOD_MOUSE4)));
        assert_eq!(best, None);
        // One button: recorded once it is let go.
        assert_eq!(record_step(&mut best, Some((5, 2))), None);
        assert_eq!(record_step(&mut best, None), Some((5, 2)));
        // A key combination: at once.
        assert_eq!(record_step(&mut best, Some((0x4d, 4))), Some((0x4d, 4)));
        // The pressed buttons, the highest one as the key.
        let held = |set: &'static [u32]| mouse_combo(|vk| set.contains(&vk), 0);
        assert_eq!(held(&[5, 6]), Some((6, MOD_MOUSE4)));
        assert_eq!(held(&[MIDDLE_BUTTON, 5]), Some((5, MOD_MIDDLE)));
        assert_eq!(held(&[]), None);
    }

    #[test]
    fn shortcuts_with_mouse_buttons_overlap_when_one_press_sets_off_both() {
        let both = (6, MOD_MOUSE4);
        assert!(combos_overlap((6, 0), both), "Mouse 5 alone fires on the way to both");
        assert!(combos_overlap(both, (5, 0)));
        assert!(combos_overlap(both, (6, MOD_MOUSE4 | 2)), "both, and Ctrl + both");
        assert!(!combos_overlap((5, 2), (6, MOD_MOUSE4 | 4)), "Ctrl + Mouse 4, Shift + both");
        assert!(!combos_overlap((6, 0), (5, MOD_MIDDLE)));
        assert!(!combos_overlap(both, (0x4d, 4)));
        // Unchanged: keys, and one mouse button.
        assert!(combos_overlap((0x4d, 4), (0x4d, 4)) && !combos_overlap((0x4d, 4), (0x4d, 2)));
        assert!(combos_overlap((5, 0), (5, 2)) && !combos_overlap((5, 4), (5, 2)));
        assert_eq!(crate::overlay::shortcut_keys(6, MOD_MOUSE4 | 2), ["CTRL", "MOUSE 4", "MOUSE 5"]);
    }

    #[test]
    fn the_overlay_lock_is_evaluated_independently_of_custom_keybinds() {
        // Toggle Overlay Lock on Shift + ` while the overlay is over a game.
        let mut st = KeyState::default();
        assert!(eval_combo(Some((0xc0, 4)), &mut st, |vk| vk == 0xc0, || 4, none));
        assert!(!eval_combo(Some((0xc0, 4)), &mut st, |_| false, || 0, none));
        // ` alone is typing.
        assert!(!eval_combo(Some((0xc0, 4)), &mut st, |vk| vk == 0xc0, || 0, none));
    }

    #[test]
    fn a_shortcut_uses_every_mouse_button_in_it() {
        // Mouse 4 + Mouse 5: Push to Talk on either would open with it.
        let both = (MOUSE_FORWARD, MOD_MOUSE4);
        assert!(combo_uses(both, MOUSE_BACK) && combo_uses(both, MOUSE_FORWARD));
        assert!(!combo_uses(both, MIDDLE_BUTTON) && !combo_uses(both, 0x4d) && !combo_uses(both, 0));
        // Ctrl + M is M's, not a mouse button's.
        assert!(combo_uses((0x4d, crate::overlay::MOD_CONTROL), 0x4d) && !combo_uses((0x4d, crate::overlay::MOD_CONTROL), MOUSE_BACK));
    }

    #[test]
    fn alt_on_its_own_toggles_when_let_go_with_nothing_pressed_meanwhile() {
        // Toggle Mute on Left Alt (0xa4) alone.
        const ALT: u32 = 0xa4;
        const W: u32 = 0x57;
        let others = |list: &'static [u32]| {
            move |_: u32| {
                let mut bits = [0u64; 4];
                list.iter().for_each(|vk| bits[*vk as usize / 64] |= 1 << (vk % 64));
                bits
            }
        };
        let mut st = KeyState::default();
        let mut look = |alt: bool, down: &'static [u32]| eval_combo(Some((ALT, 0)), &mut st, |vk| alt && vk == ALT, || if alt { 1 } else { 0 }, others(down));
        // Pressed: nothing yet; let go: it toggles, once.
        assert!(!look(true, &[]));
        assert!(!look(true, &[]));
        assert!(look(false, &[]));
        assert!(!look(false, &[]));
        // Alt+Tab: Tab went down while Alt was held, so no toggle.
        assert!(!look(true, &[]));
        assert!(!look(true, &[0x09]));
        assert!(!look(true, &[]));
        assert!(!look(false, &[]));
        // W held in a game the whole time doesn't stop it...
        assert!(!look(true, &[W]));
        assert!(!look(true, &[W]));
        assert!(look(false, &[W]));
        // ...but W let go and pressed again while Alt is held does.
        assert!(!look(true, &[W]));
        assert!(!look(true, &[]));
        assert!(!look(true, &[W]));
        assert!(!look(false, &[W]));
    }

    #[test]
    fn combo_held_supports_bare_keys_modifiers_combos_and_mouse_buttons() {
        use crate::overlay::{MOD_CONTROL, MOD_SHIFT};
        // Bare key: holds even while Shift or Ctrl are held too.
        assert!(combo_held((0x56, 0), |vk| vk == 0x56, || 0));
        assert!(combo_held((0x56, 0), |vk| vk == 0x56, || MOD_SHIFT));
        assert!(!combo_held((0x56, 0), |_| false, || 0));
        // Standalone modifier key (Left Alt 0xa4): holds while other keys/mods are pressed.
        assert!(combo_held((0xa4, 0), |vk| vk == 0xa4, || crate::overlay::MOD_ALT));
        assert!(combo_held((0xa4, 0), |vk| vk == 0xa4, || crate::overlay::MOD_ALT | MOD_SHIFT));
        // Ctrl + V: requires Ctrl held, allows extra Shift.
        assert!(!combo_held((0x56, MOD_CONTROL), |vk| vk == 0x56, || 0));
        assert!(combo_held((0x56, MOD_CONTROL), |vk| vk == 0x56, || MOD_CONTROL));
        assert!(combo_held((0x56, MOD_CONTROL), |vk| vk == 0x56, || MOD_CONTROL | MOD_SHIFT));
        // Multi-button mouse combo: Mouse 4 + Mouse 5.
        assert!(!combo_held((MOUSE_FORWARD, MOD_MOUSE4), |vk| vk == MOUSE_FORWARD, || 0));
        assert!(combo_held((MOUSE_FORWARD, MOD_MOUSE4), |vk| vk == MOUSE_BACK || vk == MOUSE_FORWARD, || 0));
    }

    #[test]
    fn eval_holds_handles_push_to_mute_on_mouse_5_and_ptt_actions() {
        use crate::overlay::{MOD_CONTROL, MOD_SHIFT};
        let binds = [
            WatchedBind { id: 1, action: CustomAction::PushToMute, key: MOUSE_FORWARD, mods: 0, channel_id: None },
            WatchedBind { id: 2, action: CustomAction::PushToTalk, key: 0x56, mods: 0, channel_id: None },
            WatchedBind { id: 3, action: CustomAction::PushToTalkPriority, key: 0x50, mods: MOD_CONTROL, channel_id: None },
        ];
        // Mouse 5 held with no modifiers -> PTM active.
        assert_eq!(eval_holds(&binds, |vk| vk == MOUSE_FORWARD, || 0), (false, false, true));
        // Mouse 5 held while running in a game (Shift held) -> PTM still active.
        assert_eq!(eval_holds(&binds, |vk| vk == MOUSE_FORWARD, || MOD_SHIFT), (false, false, true));
        // Mouse 5 released -> PTM off.
        assert_eq!(eval_holds(&binds, |_| false, || 0), (false, false, false));
        // Normal PTT held.
        assert_eq!(eval_holds(&binds, |vk| vk == 0x56, || 0), (true, false, false));
        // Priority PTT requires Ctrl.
        assert_eq!(eval_holds(&binds, |vk| vk == 0x50, || 0), (false, false, false));
        assert_eq!(eval_holds(&binds, |vk| vk == 0x50, || MOD_CONTROL), (false, true, false));
        // Both Mouse 5 and normal PTT held simultaneously.
        assert_eq!(eval_holds(&binds, |vk| vk == MOUSE_FORWARD || vk == 0x56, || 0), (true, false, true));
        // is_bound protects MOUSE_FORWARD from app-level mouse back navigation.
        set_custom_keybinds(binds.to_vec());
        if cfg!(windows) {
            assert!(is_bound(MOUSE_FORWARD));
        }
        set_custom_keybinds(Vec::new());
    }
}
