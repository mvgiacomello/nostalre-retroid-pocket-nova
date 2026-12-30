//! What the game's own archives must give the client, checked against a real set of them:
//! `NOSTALRE_GAME_DATA=<dir with data.grf> cargo test -p nostalre-game --test game_data`. Skipped without it:
//! the files are not ours to ship.

use nostalre_formats::gat::GatFile;
use nostalre_formats::grf::GrfArchive;

fn archives() -> Option<GrfArchive> {
    let Ok(dir) = std::env::var("NOSTALRE_GAME_DATA") else {
        eprintln!("SKIPPED: NOSTALRE_GAME_DATA not set");
        return None;
    };
    let paths: Vec<String> = ["data.grf", "official_data.grf", "kro_data.grf"]
        .iter()
        .map(|name| format!("{dir}/{name}"))
        .filter(|path| std::path::Path::new(path).exists())
        .collect();
    Some(GrfArchive::open_layered(&paths, None).expect("the archives open"))
}

#[test]
fn the_novice_academys_portraits_are_found_as_its_scripts_name_them() {
    let Some(grf) = archives() else { return };
    for name in ["nov_lumin01.bmp", "fly_trock.bmp", "nov_lumin01"] {
        let path = nostalre_resources::ui::illust::named(name);
        assert!(grf.file_exists(&path), "{path}");
    }
}

#[test]
fn the_login_has_a_picture_and_a_sound() {
    use nostalre_game::sound::tables::ui;
    let Some(grf) = archives() else { return };
    let any = |paths: &[String]| paths.iter().any(|path| grf.file_exists(path));
    assert!(any(&[
        nostalre_resources::ui::RAG_TITLE,
        nostalre_resources::ui::T_LOGIN,
    ]
    .map(str::to_string)));
    assert!(any(
        &[ui::LOGIN, ui::BUTTON].map(nostalre_resources::sound::sfx)
    ));
}

/// Maps the archives have no minimap picture of still show their floor
#[test]
fn a_map_without_a_minimap_picture_draws_one_from_its_cells() {
    use nostalre_game::minimap_image::{SIZE, from_gat};
    let Some(grf) = archives() else { return };
    // an interior and an instance among them
    for map in ["iz_int02", "int_land02", "prt_in", "1@orcs"] {
        let picture = nostalre_resources::ui::minimap::of(map);
        assert!(!grf.file_exists(&picture), "{map}");
        let data = grf.read_file(&nostalre_resources::map::gat(map)).unwrap();
        let gat = GatFile::parse(&data).unwrap();
        let image = from_gat(&gat);
        let dark = &image[..4];
        let floor = image.chunks_exact(4).filter(|p| *p != dark).count();
        let share = floor as f32 / (SIZE * SIZE) as f32;
        assert!((0.02..0.98).contains(&share), "{map}: {share} is floor");
    }
}
