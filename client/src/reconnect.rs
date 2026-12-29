//! Back into the game after the connection was lost: the app restarts a server that died, and this logs in again
//! as the hub's account and enters the same character, under a screen that says so and lets the player leave
//! (`account::draw_reconnecting`). [`Reconnect`] decides when; the login itself is the hub's own way in, which
//! runs by itself once `RequestLogin` is asked for (`events::connection`).
//!
//! Tries are spaced: the servers block an address for ten minutes after `ddos_count` connections less than
//! `ddos_interval` (3 s) apart (`conf/packet_athena.conf`), and each try connects once to each of them.

use std::time::{Duration, Instant};

use crate::App;
use crate::input::auto_fight::Stop;
use nostalre_game::app_state::AppState;
use nostalre_network::NetworkCommand;
use nostalre_ui_component::account::ReconnectView;

use crate::events::lifecycle::SessionChange;

/// How long after a failed try the next one starts, the last one from then on. All over the 3 s above
const DELAYS: [Duration; 5] = [
    Duration::from_secs(4),
    Duration::from_secs(4),
    Duration::from_secs(6),
    Duration::from_secs(10),
    Duration::from_secs(15),
];
/// A server that took the connection and says nothing for this long does not answer
const ANSWER_WITHIN: Duration = Duration::from_secs(30);
/// From here on the screen says that the servers may need the hub's help
const LONG: Duration = Duration::from_secs(90);
/// The Leave button's key counts only from here: B may be down for the fight when the screen comes
const LEAVE_AFTER: Duration = Duration::from_millis(700);

/// The server means these: coming back would throw out whoever took over, or walk past a GM
/// (`PacketScNotifyBan`'s texts)
pub(crate) fn is_final(reason: &str) -> bool {
    [
        nostalre_network::handler::BAN_OTHER_LOGIN,
        nostalre_network::handler::BAN_TIME_RAN_OUT,
        nostalre_network::handler::BAN_BY_GM,
    ]
    .contains(&reason)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Waiting {
        due: Instant,
    },
    /// Logging in, a server's last answer when
    Trying {
        answered: Instant,
    },
}

/// What a frame has to do
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Nothing,
    Login,
    /// No answer: the try is over
    TimedOut,
}

#[derive(Debug)]
pub(crate) struct Reconnect {
    pub(crate) char_id: u32,
    name: String,
    lost: Instant,
    failed: usize,
    state: State,
}

impl Reconnect {
    pub(crate) fn new(char_id: u32, name: String, now: Instant) -> Self {
        Self {
            char_id,
            name,
            lost: now,
            failed: 0,
            state: State::Waiting {
                due: now + DELAYS[0],
            },
        }
    }

    fn step(&mut self, now: Instant) -> Step {
        match self.state {
            State::Waiting { due } if now >= due => {
                self.state = State::Trying { answered: now };
                Step::Login
            }
            State::Trying { answered } if now.duration_since(answered) >= ANSWER_WITHIN => {
                Step::TimedOut
            }
            _ => Step::Nothing,
        }
    }

    /// A server answered: the way in goes on
    fn answered(&mut self, now: Instant) {
        if let State::Trying { answered } = &mut self.state {
            *answered = now;
        }
    }

    /// The try is over. One try fails once: what comes after it (the close behind a refusal) changes nothing
    fn failed(&mut self, now: Instant) -> bool {
        let State::Trying { .. } = self.state else {
            return false;
        };
        self.failed += 1;
        let delay = DELAYS[self.failed.min(DELAYS.len() - 1)];
        self.state = State::Waiting { due: now + delay };
        true
    }

    fn view(&self, now: Instant) -> ReconnectView {
        let away = now.duration_since(self.lost);
        ReconnectView {
            line: match self.state {
                State::Trying { .. } => format!("Going back in as {}…", self.name),
                State::Waiting { due } => {
                    let left = due.saturating_duration_since(now).as_secs() + 1;
                    format!("Trying again in {left} s…")
                }
            },
            note: if away >= LONG {
                format!(
                    "No luck for {} min. Leave and start again from the first screen: that restarts the servers.",
                    away.as_secs().div_ceil(60)
                )
            } else {
                "The game keeps trying. Nothing to do.".to_string()
            },
            can_leave: away >= LEAVE_AFTER,
        }
    }
}

impl App {
    /// The connection went in the middle of the game. False when there is no way back in by itself: no hub
    /// account, switched off, or the server meant it
    pub(crate) fn start_reconnect(&mut self, reason: &str) -> bool {
        if !self.config.reconnects() || is_final(reason) {
            return false;
        }
        let Some((char_id, name)) = self
            .game
            .session
            .selected_character
            .as_ref()
            .map(|c| (c.gid, c.name.clone()))
        else {
            return false;
        };
        tracing::warn!("connection lost ({reason}): going back in by itself");
        self.stop_auto_fight(Stop::Player);
        // what the hub shows, and the windows' places, before the world is cleared
        self.save_player_snapshot();
        self.capture_window_state();
        self.config.save("config.json");
        self.windows.close_session();
        self.game.pending_confirms = Default::default();
        self.on_session_change(SessionChange::Resurrect);
        self.on_session_change(SessionChange::MapChange);
        self.on_session_change(SessionChange::Logout);
        self.reconnect = Some(Reconnect::new(char_id, name, Instant::now()));
        self.leave_servers();
        self.solo_entering = true;
        true
    }

    /// Back to where a login starts, whatever step the last one got to
    fn leave_servers(&mut self) {
        self.channel.send_cmd(NetworkCommand::Disconnect);
        self.select_retry = None;
        self.char_select_window = None;
        self.server_list_window = None;
        self.game.session.login_session = None;
        self.game.session.app_state = AppState::Login;
        self.account_dialog.dismiss();
    }

    /// The try ended without the character in the game: the next one is due later. False when none was under way
    pub(crate) fn reconnect_failed(&mut self, why: &str) -> bool {
        let Some(reconnect) = &mut self.reconnect else {
            return false;
        };
        if reconnect.failed(Instant::now()) {
            tracing::info!("still no way back in ({why}), try {}", reconnect.failed);
            self.leave_servers();
        }
        true
    }

    /// A step of the way in worked
    pub(crate) fn reconnect_answered(&mut self) {
        if let Some(reconnect) = &mut self.reconnect {
            reconnect.answered(Instant::now());
        }
    }

    /// The character is in the game
    pub(crate) fn reconnected(&mut self) {
        if let Some(reconnect) = self.reconnect.take() {
            let secs = reconnect.lost.elapsed().as_secs();
            tracing::info!("back in the game after {secs} s");
            self.windows
                .chat_window
                .add_system("The connection was lost. You are back.".to_string());
        }
    }

    /// Once a frame
    pub(crate) fn reconnect_frame(&mut self, now: Instant) {
        let step = self
            .reconnect
            .as_mut()
            .map_or(Step::Nothing, |r| r.step(now));
        match step {
            Step::Nothing => {}
            Step::TimedOut => {
                self.reconnect_failed("no answer");
            }
            Step::Login => {
                if let Some(solo) = self.config.solo.clone() {
                    self.send_login(&solo.username, &solo.password);
                }
            }
        }
    }

    pub(crate) fn reconnect_view(&self, now: Instant) -> Option<ReconnectView> {
        self.reconnect.as_ref().map(|r| r.view(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEC: Duration = Duration::from_secs(1);

    fn lost(now: Instant) -> Reconnect {
        Reconnect::new(150_001, "Nova".into(), now)
    }

    /// The servers' guard, as rAthena's `connect_check_` counts: connections closer than 3 s add up, the fifth
    /// blocks
    #[test]
    fn an_hour_of_tries_never_trips_the_servers_connection_guard() {
        let start = Instant::now();
        let mut reconnect = lost(start);
        let mut now = start;
        let mut logins = Vec::new();
        while now < start + 3600 * SEC {
            if reconnect.step(now) == Step::Login {
                logins.push(now);
                // refused at once: nothing listens there
                assert!(reconnect.failed(now));
            }
            now += Duration::from_millis(16);
        }
        assert!(logins[0] >= start + 3 * SEC, "the login may be fresh");
        assert!(logins.windows(2).all(|w| w[1] - w[0] > 3 * SEC));
        assert!(
            logins.len() > 200,
            "it does not give up: {} tries",
            logins.len()
        );
    }

    #[test]
    fn a_try_fails_once_and_the_next_waits_its_turn() {
        let now = Instant::now();
        let mut reconnect = lost(now);
        assert!(!reconnect.failed(now), "none was made yet");
        let first = now + DELAYS[0];
        assert_eq!(reconnect.step(first), Step::Login);
        assert_eq!(reconnect.step(first + SEC), Step::Nothing);
        assert!(reconnect.failed(first + SEC));
        // the server's reason, then the close behind it
        assert!(!reconnect.failed(first + SEC));
        assert_eq!(reconnect.failed, 1);
        assert_eq!(reconnect.step(first + 2 * SEC), Step::Nothing);
        assert_eq!(reconnect.step(first + SEC + DELAYS[1]), Step::Login);
    }

    #[test]
    fn a_server_that_says_nothing_ends_the_try_and_one_that_answers_does_not() {
        let now = Instant::now();
        let mut reconnect = lost(now);
        let first = now + DELAYS[0];
        reconnect.step(first);
        let quiet = first + ANSWER_WITHIN;
        assert_eq!(reconnect.step(quiet - SEC), Step::Nothing);
        reconnect.answered(quiet - SEC);
        assert_eq!(reconnect.step(quiet), Step::Nothing);
        assert_eq!(reconnect.step(quiet + ANSWER_WITHIN), Step::TimedOut);
    }

    #[test]
    fn the_screen_says_what_it_does_and_when_help_is_needed() {
        let now = Instant::now();
        let mut reconnect = lost(now);
        let view = reconnect.view(now);
        assert_eq!(view.line, "Trying again in 5 s…");
        assert!(!view.can_leave, "B was down for the fight");
        assert!(reconnect.view(now + SEC).can_leave);
        reconnect.step(now + DELAYS[0]);
        assert!(reconnect.view(now + DELAYS[0]).line.contains("Nova"));
        let long = reconnect.view(now + 100 * SEC).note;
        assert!(long.contains("2 min") && long.contains("Leave"), "{long}");
    }

    #[test]
    fn what_the_server_means_is_not_undone() {
        use nostalre_network::handler::notify_ban_reason;
        let last: Vec<u8> = (0..=20)
            .filter(|&c| is_final(notify_ban_reason(c)))
            .collect();
        // another login, no time left, a GM
        assert_eq!(last, [2, 10, 15]);
        assert!(!is_final("connection closed"));
    }
}
