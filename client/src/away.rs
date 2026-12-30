//! The game left the screen (Android's Home, the power button) and came back. The world goes on without the player,
//! so the solo server is told (`@away`, `server/src/map/away.cpp`): it saves, halts the character and its
//! companions, and has monsters let go. Any act ends that there, so nothing may act from here either: auto fight,
//! held buttons and the companions' AI all rest until the player is back.
//!
//! [`KeepScreenOn`] is the other side: with a controller or auto fight nothing touches the screen, and Android would
//! put it out in the middle of a fight.

use std::time::{Duration, Instant};

use crate::App;
use crate::input::auto_fight::Stop;
use nostalre_game::app_state::AppState;
use nostalre_network::build_chat_packet;

/// How often what the servers send is taken in while nothing is drawn
pub(crate) const OFF_SCREEN_TICK: Duration = Duration::from_secs(1);
/// Nobody plays any more: Android's own screen timeout goes on from here
const IDLE_AFTER: Duration = Duration::from_secs(10 * 60);

/// What the server was last told
#[derive(Debug, Default)]
pub(crate) struct Away {
    told: bool,
    /// Said since the last warp: the server drops all talk of a character between two maps
    unheard: bool,
}

impl Away {
    /// The command that brings the server up to date, if any
    fn command(&mut self, away: bool) -> Option<&'static str> {
        if away == self.told {
            return None;
        }
        self.told = away;
        self.unheard = true;
        Some(Self::words(away))
    }

    fn words(away: bool) -> &'static str {
        if away { "@away on" } else { "@away off" }
    }

    /// The character stands on the next map: what may have been said on the way there is said again
    fn landed(&mut self) -> Option<&'static str> {
        std::mem::take(&mut self.unheard).then(|| Self::words(self.told))
    }

    /// A new session on the map server knows nothing of the last one's
    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }
}

/// Whether Android is held from putting the screen out
#[derive(Debug)]
pub(crate) struct KeepScreenOn {
    held: bool,
    last_input: Instant,
}

impl KeepScreenOn {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            held: false,
            last_input: now,
        }
    }

    /// The player pressed or touched something
    pub(crate) fn input(&mut self, now: Instant) {
        self.last_input = now;
    }

    /// The new state when it changes
    fn change(&mut self, in_game: bool, auto_fight: bool, now: Instant) -> Option<bool> {
        let played = now.saturating_duration_since(self.last_input) < IDLE_AFTER;
        let hold = in_game && (auto_fight || played);
        (hold != std::mem::replace(&mut self.held, hold)).then_some(hold)
    }
}

impl App {
    /// Android only: a desktop window that lost the focus is still played beside another
    fn is_off_screen(&self) -> bool {
        cfg!(target_os = "android") && (self.suspended || !self.window_focused)
    }

    /// The window went or came back, or the character entered the map
    pub(crate) fn screen_changed(&mut self) {
        self.apply_sound_pause();
        let away = self.is_off_screen();
        if away {
            self.stop_auto_fight(Stop::Away);
            self.stop_attacking();
            self.game.pending_casts.pending_pickup_item_id = None;
            self.game.pending_casts.pending_skill = None;
            self.game.pending_casts.pending_ground_cast = None;
            self.game.pending_casts.pending_skill_unit_cast = None;
            self.game.combat.queued_move = None;
            self.gamepad.let_go();
            if let Some(ctx) = &mut self.ui_context {
                ctx.clear_fingers();
            }
        }
        // the command is the solo server's own: another would show it to everyone as talk
        if self.config.solo.is_some()
            && self.game.session.app_state == AppState::InGame
            && let Some(command) = self.away.command(away)
        {
            self.send_command(command);
        }
    }

    /// A warp is over and the server hears the player again
    pub(crate) fn away_landed(&mut self) {
        if self.config.solo.is_some()
            && let Some(command) = self.away.landed()
        {
            self.send_command(command);
        }
    }

    /// A chat command, sent past the chat window
    pub(crate) fn send_command(&mut self, command: &str) {
        let name = self
            .game
            .session
            .selected_character
            .as_ref()
            .map_or("Unknown", |c| c.name.as_str());
        let line = format!("{name} : {command}");
        self.channel
            .send_packet(build_chat_packet(&line, self.active_packetver));
    }

    /// The companions' AI would send orders, which end the server's away
    pub(crate) fn companions_rest(&self) -> bool {
        self.is_off_screen()
    }

    pub(crate) fn keep_screen_on_frame(&mut self, now: Instant) {
        let in_game = self.game.session.app_state == AppState::InGame;
        let auto_fight = self.gamepad.auto_fight.on;
        if let Some(on) = self.keep_screen_on.change(in_game, auto_fight, now) {
            set_keep_screen_on(on);
        }
    }
}

/// Through the activity (GameActivity.kt), not `AndroidApp::set_window_flags`: that takes android-activity's lock for
/// writing, which `poll_events` holds for reading around everything winit calls, this included. It never returned.
#[cfg(target_os = "android")]
fn set_keep_screen_on(on: bool) {
    let Some(app) = crate::input::soft_keyboard::android_app() else {
        return;
    };
    if let Err(e) = tell_activity(app, on) {
        tracing::warn!("cannot tell Android to keep the screen on: {e}");
    }
}

#[cfg(target_os = "android")]
fn tell_activity(
    app: &winit::platform::android::activity::AndroidApp,
    on: bool,
) -> jni::errors::Result<()> {
    // SAFETY: both pointers are the running app's and outlive it; the activity is a global reference, which JObject
    // does not delete
    let (vm, activity) = unsafe {
        (
            jni::JavaVM::from_raw(app.vm_as_ptr().cast())?,
            jni::objects::JObject::from_raw(app.activity_as_ptr().cast()),
        )
    };
    let mut env = vm.attach_current_thread_permanently()?;
    let told = env.call_method(&activity, "keepScreenOn", "(Z)V", &[on.into()]);
    if told.is_err() {
        // left pending, it would end the app at the next call into Java
        env.exception_clear()?;
    }
    told.map(|_| ())
}

#[cfg(not(target_os = "android"))]
fn set_keep_screen_on(_on: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_hears_once_that_the_player_left_and_once_that_they_are_back() {
        let mut away = Away::default();
        assert_eq!(away.command(false), None, "it was never told otherwise");
        // the focus goes first, then the surface
        assert_eq!(away.command(true), Some("@away on"));
        assert_eq!(away.command(true), None);
        assert_eq!(away.command(false), Some("@away off"));
        assert_eq!(away.command(false), None);
    }

    #[test]
    fn what_was_said_on_the_way_to_another_map_is_said_again_there() {
        let mut away = Away::default();
        assert_eq!(away.landed(), None, "nothing was said");
        away.command(true);
        assert_eq!(away.landed(), Some("@away on"));
        assert_eq!(away.landed(), None, "that one was heard");
        away.command(false);
        assert_eq!(away.landed(), Some("@away off"));
    }

    #[test]
    fn a_new_session_is_told_again() {
        let mut away = Away::default();
        away.command(true);
        away.forget();
        assert_eq!(away.command(true), Some("@away on"));
        away.forget();
        assert_eq!(away.command(false), None);
    }

    #[test]
    fn the_screen_stays_on_while_someone_plays_or_auto_fight_does() {
        let start = Instant::now();
        let mut screen = KeepScreenOn::new(start);
        assert_eq!(
            screen.change(false, false, start),
            None,
            "a menu may go dark"
        );
        assert_eq!(screen.change(true, false, start), Some(true));
        assert_eq!(screen.change(true, false, start + IDLE_AFTER / 2), None);
        // put down and forgotten
        let later = start + IDLE_AFTER;
        assert_eq!(screen.change(true, false, later), Some(false));
        assert_eq!(screen.change(true, true, later), Some(true));
        assert_eq!(screen.change(true, false, later), Some(false));
        screen.input(later);
        assert_eq!(screen.change(true, false, later), Some(true));
        assert_eq!(screen.change(false, false, later), Some(false));
    }
}
