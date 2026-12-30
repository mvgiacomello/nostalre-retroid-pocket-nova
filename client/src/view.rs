//! The camera's two views (`CameraPrefs::view`): kRO's from above, and a third-person one low behind the character.
//! M2 and Settings switch between them, each comes back as it was left.

use crate::App;
use crate::game_state::SessionState;
use nostalre_game::camera_prefs::CameraView;
use nostalre_renderer::Camera;

impl App {
    /// M2: the other view
    pub(crate) fn switch_camera(&mut self) {
        // the aim is held by the angle the camera has now
        if self.gamepad.aim_target().is_some() {
            return;
        }
        self.config.camera.view = self.config.camera.view.other();
        self.apply_camera_view();
        self.save_config_soon();
    }

    /// The view the config names on screen; nothing when it is there already
    pub(crate) fn apply_camera_view(&mut self) {
        let third_person = self.config.camera.view == CameraView::ThirdPerson;
        let behind = self.yaw_behind_player();
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let session = &mut self.game.session;
        let camera = &mut renderer.camera;
        if camera.third_person == third_person {
            return;
        }
        session.switch_camera(camera, third_person, behind);
        renderer.refresh_fog();
        self.gamepad.zoom_ends();
        self.hold_walk();
    }

    /// The camera's yaw that looks at the player's back: a direction is as many eighths of it
    pub(crate) fn yaw_behind_player(&self) -> f32 {
        let player = self.game.world.entities.player();
        player.map_or(0.0, |p| f32::from(p.facing()) * std::f32::consts::FRAC_PI_4)
    }
}

impl SessionState {
    /// Puts the other view on screen as it was left, the third-person one `behind` the player
    fn switch_camera(&mut self, camera: &mut Camera, third_person: bool, behind: f32) {
        let leaving = camera.saved_view();
        let mut view = if third_person {
            *self.classic_view_mut() = leaving;
            self.saved_camera_third
        } else {
            self.saved_camera_third = leaving;
            *self.classic_view_mut()
        };
        if third_person {
            view.yaw = behind;
        }
        camera.set_view(third_person, view);
    }

    /// A map is entered; `camera_locked` is already its own
    pub(crate) fn camera_enters_map(&mut self, camera: &mut Camera, was_indoor: bool) {
        let indoor = self.camera_locked;
        if camera.third_person {
            // it goes on as it is (`warp_camera_to` turns it); the classic one waits as this map shows it
            let classic = self.classic_view_mut();
            *classic = classic.entering(indoor);
            return;
        }
        let leaving = camera.saved_view();
        if was_indoor {
            self.saved_camera_indoor = leaving;
        } else {
            self.saved_camera_outdoor = leaving;
        }
        camera.on_map_enter(indoor, *self.classic_view_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nostalre_renderer::camera::CameraControl;

    fn close(a: &Camera, b: &Camera) -> bool {
        (a.dest_yaw - b.dest_yaw).abs() < 1e-4
            && (a.dest_pitch - b.dest_pitch).abs() < 1e-4
            && (a.dest_distance - b.dest_distance).abs() < 1e-2
            && a.fov_y == b.fov_y
            && a.near == b.near
    }

    fn enter(session: &mut SessionState, camera: &mut Camera, indoor: bool) {
        let was = std::mem::replace(&mut session.camera_locked, indoor);
        session.camera_enters_map(camera, was);
    }

    #[test]
    fn maps_walked_in_third_person_leave_the_classic_views_alone() {
        // one player switches to third person for a round through a house, the other never does
        let mut views = [true, false].map(|switches| {
            let (mut session, mut camera) = (SessionState::new(), Camera::default());
            enter(&mut session, &mut camera, false);
            camera.rotate_by(40.0, CameraControl::default());
            camera.apply_wheel(-2.0, CameraControl::default());
            camera.set_view(false, camera.saved_view());
            if switches {
                session.switch_camera(&mut camera, true, 1.5);
                assert_eq!(camera.yaw, 1.5);
            }
            enter(&mut session, &mut camera, true);
            if switches {
                camera.apply_wheel(2.0, CameraControl::default());
            }
            enter(&mut session, &mut camera, false);
            if switches {
                let zoomed = camera.dest_distance;
                assert!(zoomed != 116.0, "it keeps its own zoom over a map");
                session.switch_camera(&mut camera, false, 0.0);
                assert_eq!(session.saved_camera_third.distance, zoomed);
            }
            camera
        });
        let [there_and_back, stayed] = &mut views;
        assert!(close(there_and_back, stayed));
    }
}
