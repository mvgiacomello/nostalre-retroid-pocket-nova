//! What is behind the map: kRO's black, or the map's own colour, as the classic view hardly ever shows it. The
//! third-person view looks at the horizon, so a map under the open sky gets a sky there, and fog where the map ends.

use crate::App;
use nostalre_formats::fog_table::FogEntry;
use nostalre_game::data_table::{map_cloud_table, map_position_table::MapPositionTable};
use nostalre_renderer::wgpu;

const DAY_SKY: [f32; 3] = [0.62, 0.75, 0.88];
/// How much of a map's fog colour is in its sky: many are strong, Prontera's fields have a bright green
const FOG_IN_SKY: f32 = 0.35;
/// How much darker the sky is at night
const NIGHT_DARKENS: f32 = 0.85;
/// The night fades in; the sky follows it in steps of this
const NIGHT_STEP: f32 = 0.02;
/// Some 500 to 1100 units away
const FAR_FOG: (f32, f32) = (0.33, 0.73);

/// The sky of the map the player is on
#[derive(Default)]
pub(crate) struct MapSky {
    /// The colour kRO gives the map; most have none and stay black
    background: Option<[f32; 3]>,
    open: bool,
    fog: Option<FogEntry>,
    /// The night it was last shown for
    night: f32,
}

impl MapSky {
    pub(crate) fn new(
        map_name: &str,
        indoor: bool,
        fog: Option<FogEntry>,
        world: Option<&MapPositionTable>,
    ) -> Self {
        let background = map_cloud_table::map_background_color(map_name);
        // a few dungeons are on the world map too
        let on_world_map = world.is_some_and(|world| world.rect(map_name).is_some())
            && !nostalre_game::map_key(map_name).contains("_dun");
        Self {
            background,
            open: !indoor && (background.is_some() || on_world_map),
            fog,
            night: 0.0,
        }
    }

    /// The colour behind the map, and the fog
    fn shown(&self, third_person: bool, fog_on: bool) -> ([f32; 3], Option<FogEntry>) {
        let fog = self.fog.filter(|_| fog_on);
        if !(third_person && self.open) {
            return (self.background.unwrap_or_default(), fog);
        }
        let haze = |fog: FogEntry| {
            std::array::from_fn(|i| DAY_SKY[i] + (fog.color[i] - DAY_SKY[i]) * FOG_IN_SKY)
        };
        let sky = self.background.or(fog.map(haze)).unwrap_or(DAY_SKY);
        let sky = sky.map(|c| c * (1.0 - NIGHT_DARKENS * self.night));
        let (near, far) = fog.map_or(FAR_FOG, |fog| (fog.near, fog.far));
        // of the sky's colour, so the end of the map is not seen
        let fog = fog_on.then_some(FogEntry {
            near,
            far,
            color: sky,
            factor: 1.0,
        });
        (sky, fog)
    }

    /// Whether the night has moved on enough to show
    fn follow(&mut self, night: f32) -> bool {
        let moved = (night - self.night).abs() >= NIGHT_STEP;
        if moved {
            self.night = night;
        }
        moved
    }
}

impl App {
    /// After the map, the view or the Fog switch changed
    pub(crate) fn show_sky(&mut self) {
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        let third_person = renderer.camera.third_person;
        let ([r, g, b], fog) = self.map_sky.shown(third_person, self.config.fog);
        renderer.clear_color = wgpu::Color {
            r: f64::from(r),
            g: f64::from(g),
            b: f64::from(b),
            a: 1.0,
        };
        renderer.set_fog(fog);
    }

    /// Each frame: the sky darkens with the night
    pub(crate) fn update_sky(&mut self) {
        let night = self.renderer.as_ref().map(|renderer| renderer.night_now());
        if night.is_some_and(|night| self.map_sky.follow(night)) {
            self.show_sky();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [f32; 3] = [0.0; 3];

    fn sky(map: &str, indoor: bool, fog: Option<FogEntry>) -> MapSky {
        let line = |map: &str| format!("0#{map}.rsw#10#10#20#20#\n");
        let world = ["prt_fild08", "tur_dun01", "prt_in"].map(line).concat();
        let world = MapPositionTable::parse(world.as_bytes());
        assert!(world.rect("prt_fild08").is_some());
        MapSky::new(map, indoor, fog, Some(&world))
    }

    fn green_fog() -> FogEntry {
        FogEntry {
            near: 0.1,
            far: 0.9,
            color: [0.0, 1.0, 0.0],
            factor: 0.5,
        }
    }

    #[test]
    fn only_a_map_under_the_open_sky_gets_one() {
        for (map, indoor, blue) in [
            ("prt_fild08.rsw", false, true),
            ("prt_in.rsw", true, false),
            ("tur_dun01.rsw", false, false),
            ("prt_sewb1.rsw", false, false),
        ] {
            let sky = sky(map, indoor, None);
            let (color, fog) = sky.shown(true, true);
            assert_eq!(color, if blue { DAY_SKY } else { BLACK }, "{map}");
            assert_eq!(fog.map(|fog| fog.color), blue.then_some(color), "{map}");
            // the classic view is kRO's again
            let (color, fog) = sky.shown(false, true);
            assert!(color == BLACK && fog.is_none(), "{map}");
        }
    }

    #[test]
    fn the_maps_own_colour_and_fog_are_kept() {
        let field = sky("prt_fild08", false, Some(green_fog()));
        let (color, fog) = field.shown(true, true);
        // greener than others, but still a sky
        assert!(color[1] > DAY_SKY[1] && color[2] > color[0] && color != green_fog().color);
        assert_eq!(
            fog.map(|fog| (fog.near, fog.far, fog.color)),
            Some((0.1, 0.9, color))
        );
        let (color, fog) = field.shown(false, true);
        assert_eq!(color, BLACK);
        assert_eq!(fog.map(|fog| fog.color), Some(green_fog().color));

        let yuno = sky("yuno", false, None);
        let own = map_cloud_table::map_background_color("yuno").unwrap();
        assert_eq!(yuno.shown(true, true).0, own);
        assert_eq!(yuno.shown(false, true).0, own);
        assert!(yuno.shown(false, true).1.is_none());
    }

    #[test]
    fn fog_switched_off_stays_off() {
        for fog in [None, Some(green_fog())] {
            let (color, shown) = sky("prt_fild08", false, fog).shown(true, false);
            // and lends the sky no colour
            assert!(color == DAY_SKY && shown.is_none());
        }
    }

    #[test]
    fn the_sky_darkens_with_the_night() {
        let mut field = sky("prt_fild08", false, None);
        assert!(!field.follow(0.01));
        assert!(field.follow(1.0) && !field.follow(1.0));
        let (color, fog) = field.shown(true, true);
        assert!(color[2] < 0.15 && color[2] > 0.1);
        assert_eq!(fog.map(|fog| fog.color), Some(color));

        let mut yuno = sky("yuno", false, None);
        let (own, _) = yuno.shown(false, true);
        yuno.follow(1.0);
        assert!(yuno.shown(true, true).0[2] < 0.2);
        assert_eq!(yuno.shown(false, true).0, own);
    }
}
