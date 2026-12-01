//! The window's floor is what its columns need: the margins (10 on each side and between the rail
//! and the sheet), the rail (272), the spine (52), the terminal (480) and the reading (360,
//! `TERMINAL_MIN` and `READING_MIN` in `src/lib/layout.ts`). Narrower, the grid holds the terminal
//! and the reading column is the one that goes.

fn conf() -> serde_json::Value {
    serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
}

#[test]
fn the_window_is_never_narrower_than_its_columns() {
    assert_eq!(
        conf()["app"]["windows"][0]["minWidth"],
        10 + 272 + 10 + 480 + 52 + 360 + 10
    );
}

#[test]
fn the_sky_reaches_the_edge_of_the_window() {
    let conf = conf();
    let window = &conf["app"]["windows"][0];
    assert_eq!(window["titleBarStyle"], "Overlay");
    assert_eq!(window["hiddenTitle"], true);
    assert_eq!(window["trafficLightPosition"]["x"], 22);
}

/// The three buttons of macOS sit in the middle of the rail's top strip (`.lights`, 34 high, below
/// the 10 of margin). tao's `y` is not where a button starts: it makes the title bar `14 + y`
/// high, and macOS 27 keeps each 14-high button 9 above that bar's bottom, so a button starts at
/// `y - 9`. Measured on 27.2 with tao 0.37.2's own inset; `y: 20` put them 1 under the glass edge.
#[test]
fn the_window_buttons_sit_in_the_middle_of_the_rails_top_strip() {
    let (button, above_bar_bottom, margin, strip) = (14, 9, 10, 34);
    let y = conf()["app"]["windows"][0]["trafficLightPosition"]["y"]
        .as_i64()
        .unwrap();
    assert_eq!(y - above_bar_bottom, margin + (strip - button) / 2);
}

#[test]
fn the_rail_and_the_sheet_can_drag_the_window() {
    let capability: serde_json::Value =
        serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
    let permissions = capability["permissions"].as_array().unwrap();
    assert!(
        permissions
            .iter()
            .any(|p| p == "core:window:allow-start-dragging")
    );
}
