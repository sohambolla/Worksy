//! UI settings in settings.toml: zoom rules, created on demand, restored, never in the DB.

use worksy_core::{Settings, ZOOM_MAX, ZOOM_MIN};

#[test]
fn zoom_steps_by_ten_within_range() {
    let mut s = Settings::default();
    assert_eq!(s.zoom, 100);
    assert!(s.step_zoom(1));
    assert_eq!(s.zoom, 110);
    assert!(s.step_zoom(-2));
    assert_eq!(s.zoom, 90);
    for _ in 0..30 {
        s.step_zoom(1);
    }
    assert_eq!(s.zoom, ZOOM_MAX);
    assert!(!s.step_zoom(1), "stays at the top");
    for _ in 0..30 {
        s.step_zoom(-1);
    }
    assert_eq!(s.zoom, ZOOM_MIN);
    assert!(!s.step_zoom(-1), "stays at the bottom");
    assert!(s.set_zoom(100));
    assert!(!s.set_zoom(100));
}

#[test]
fn saved_on_demand_and_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("config/worksy/settings.toml");
    assert_eq!(Settings::load(&file), Settings::default(), "no file yet");
    assert!(!file.exists(), "loading creates nothing");

    let mut s = Settings::default();
    s.step_zoom(5);
    s.save(&file).unwrap();
    assert_eq!(Settings::load(&file).zoom, 150);
}

#[test]
fn bad_or_odd_values_fall_back_into_range() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.toml");
    for (text, want) in [
        ("zoom = 1000\n", ZOOM_MAX),
        ("zoom = 5", ZOOM_MIN),
        ("zoom = 137", 140),
        ("zoom = big", 100),
        ("garbage", 100),
        ("# c\n  zoom=120  \n", 120),
    ] {
        std::fs::write(&file, text).unwrap();
        assert_eq!(Settings::load(&file).zoom, want, "{text:?}");
    }
}

#[test]
fn system_theme_persists_and_resolves_by_desktop_mode() {
    use worksy_core::Theme;
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("settings.toml");
    let mut s = Settings::default();
    assert_eq!(
        s.flavour(false),
        Theme::Mocha,
        "fixed flavour ignores the desktop"
    );
    s.system_theme = true;
    s.save(&file).unwrap();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("theme = \"system\"")
    );
    let s = Settings::load(&file);
    assert!(s.system_theme);
    assert_eq!(s.flavour(false), Theme::Latte, "light desktop");
    assert_eq!(s.flavour(true), Theme::Mocha, "dark desktop");
    std::fs::write(&file, "theme = \"frappe\"\n").unwrap();
    let s = Settings::load(&file);
    assert!(!s.system_theme);
    assert_eq!(s.flavour(false), Theme::Frappe);
}
