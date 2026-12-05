//! The importer against small Lottie documents written here from the public lottie-spec.

use super::*;
use anicraft_doc::Paint;
use serde_json::json;

fn doc(layers: Json) -> Vec<u8> {
    json!({"v": "5.7.0", "fr": 24, "ip": 0, "op": 24, "w": 320, "h": 180, "nm": "Test", "layers": layers}).to_string().into_bytes()
}

fn tr(p: [f64; 2]) -> Json {
    json!({"ty": "tr", "a": {"a": 0, "k": [0, 0]}, "p": {"a": 0, "k": p}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}})
}

fn red_square() -> Json {
    json!({"ty": "gr", "nm": "Square", "it": [
        {"ty": "rc", "p": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [40, 40]}, "r": {"a": 0, "k": 0}},
        {"ty": "fl", "c": {"a": 0, "k": [1, 0, 0, 1]}, "o": {"a": 0, "k": 100}, "r": 1},
        tr([0.0, 0.0])
    ]})
}

fn layer(ks: Json, shapes: Json) -> Json {
    json!({"ty": 4, "nm": "Box", "ind": 1, "ip": 0, "op": 24, "st": 0, "ks": ks, "shapes": shapes})
}

fn still(p: [f64; 2]) -> Json {
    json!({"a": {"a": 0, "k": [0, 0]}, "p": {"a": 0, "k": p}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}})
}

fn bounds_at(d: &Document, frame: u32) -> anicraft_geom::Rect {
    let dl = anicraft_doc::evaluate(d, frame);
    dl.items.iter().fold(anicraft_geom::Rect::EMPTY, |r, i| r.union(&i.path.bounds().transformed(&i.transform)))
}

#[test]
fn a_still_shape_layer_is_drawn_where_it_stands_in_its_colour() {
    let (d, report) = import(&doc(json!([layer(still([100.0, 60.0]), json!([red_square()]))]))).expect("imports");
    assert_eq!((d.stage.width, d.stage.height), (320, 180));
    assert!(d.timeline(0).frame_count() >= 24, "the composition's frames");
    let b = bounds_at(&d, 0);
    assert!((b.center().x - 100.0).abs() < 0.5 && (b.center().y - 60.0).abs() < 0.5, "centred on the layer's position: {b:?}");
    assert!((b.width() - 40.0).abs() < 0.5, "the rectangle's size: {b:?}");
    let dl = anicraft_doc::evaluate(&d, 0);
    assert!(matches!(dl.items.first().and_then(|i| i.fill.clone()), Some(Paint::Solid(c)) if c.r > 0.99 && c.g < 0.01));
    assert!(report.notes.is_empty(), "nothing left out: {:?}", report.notes);
    assert!(d.library.is_empty(), "a still layer needs no symbol");
}

#[test]
fn a_moving_layer_becomes_a_motion_tween_that_keeps_its_ease() {
    // From x 50 to 270 over 23 frames, easing in (slow start).
    let p = json!({"a": 1, "k": [
        {"t": 0, "s": [50, 90], "o": {"x": [0.6], "y": [0]}, "i": {"x": [1], "y": [1]}},
        {"t": 23, "s": [270, 90]}
    ]});
    let ks = json!({"a": {"a": 0, "k": [0, 0]}, "p": p, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}});
    let (d, report) = import(&doc(json!([layer(ks, json!([red_square()]))]))).expect("imports");
    assert_eq!(report.tweens, 1);
    let key = d.timeline(0).layers.first().and_then(|l| l.keyframe_at(0)).expect("a keyframe");
    let motion = key.motion.as_ref().expect("a motion tween");
    let x = motion.tracks.iter().find(|t| t.property == Property::X).expect("an X track");
    assert_eq!(x.keys.iter().map(|k| k.frame).collect::<Vec<_>>(), vec![0, 23], "one key per Lottie key");
    assert!(matches!(x.keys.first().map(|k| &k.ease), Some(Easing::CubicBezier(..))), "the ease is kept");
    let at = |f: u32| bounds_at(&d, f).center().x;
    assert!((at(0) - 50.0).abs() < 0.5 && (at(23) - 270.0).abs() < 0.5, "the ends: {} {}", at(0), at(23));
    assert!(at(12) < 160.0, "easing in: behind the straight line half way ({})", at(12));
    assert_eq!(d.library.len(), 1, "the artwork is a symbol");
}

#[test]
fn layers_keep_their_order_and_what_cannot_come_across_is_named() {
    let trim = json!({"ty": "tm", "s": {"a": 0, "k": 0}, "e": {"a": 0, "k": 50}, "o": {"a": 0, "k": 0}, "m": 1});
    let top = json!({"ty": 4, "nm": "Top", "ind": 1, "ip": 0, "op": 24, "ks": still([50.0, 50.0]), "shapes": [red_square(), trim]});
    let bottom = json!({"ty": 1, "nm": "Back", "ind": 2, "ip": 0, "op": 24, "ks": still([0.0, 0.0]), "sc": "#3366cc", "sw": 320, "sh": 180});
    let (d, report) = import(&doc(json!([top, bottom]))).expect("imports");
    let names: Vec<&str> = d.timeline(0).layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, vec!["Top", "Back"], "topmost first, as in the file");
    assert!(report.notes.contains_key("trim paths"), "{:?}", report.notes);
    assert!(report.summary().contains("trim paths"));
}

#[test]
fn a_layer_shows_only_between_its_in_and_out_points() {
    let mut l = layer(still([100.0, 60.0]), json!([red_square()]));
    l["ip"] = json!(6);
    l["op"] = json!(12);
    let (d, _) = import(&doc(json!([l]))).expect("imports");
    let drawn = |f: u32| !anicraft_doc::evaluate(&d, f).items.is_empty();
    assert!(!drawn(0) && drawn(6) && drawn(11) && !drawn(12));
}

#[test]
fn a_dotlottie_archive_opens_its_first_animation() {
    let json = doc(json!([layer(still([100.0, 60.0]), json!([red_square()]))]));
    let manifest = json!({"version": "1", "animations": [{"id": "walk"}]}).to_string().into_bytes();
    let zip = craft_lottie::zip::store(&[("manifest.json".to_string(), manifest), ("animations/walk.json".to_string(), json)]);
    assert!(sniff(&zip));
    let (d, _) = import(&zip).expect("imports");
    assert!(!bounds_at(&d, 0).is_empty());
}

#[test]
fn hostile_documents_never_panic() {
    let good = doc(json!([layer(still([100.0, 60.0]), json!([red_square()]))]));
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for cut in (0..good.len()).step_by(7) {
        let _ = import(good.get(..cut).unwrap_or_default());
    }
    for _ in 0..300 {
        let mut bad = good.clone();
        for _ in 0..4 {
            let i = (next() as usize) % bad.len();
            let c = b"0123456789-.e[]{},:\"aktsp9"[(next() as usize) % 26];
            if let Some(b) = bad.get_mut(i) {
                *b = c;
            }
        }
        if let Ok((d, _)) = import(&bad) {
            let _ = anicraft_doc::evaluate(&d, 0);
        }
    }
    // Values of the wrong kind and absurd sizes.
    for odd in [
        json!({"w": 1e30, "h": -5, "fr": 0, "ip": 10, "op": 5, "layers": [{"ty": 4, "shapes": [{"ty": "sr", "pt": {"a": 0, "k": 1e9}}]}]}),
        json!({"w": 10, "h": 10, "layers": [{"ty": 0, "refId": "a"}], "assets": [{"id": "a", "layers": [{"ty": 0, "refId": "a"}]}]}),
    ] {
        if let Ok((d, _)) = import(odd.to_string().as_bytes()) {
            let _ = anicraft_doc::evaluate(&d, 0);
        }
    }
}
