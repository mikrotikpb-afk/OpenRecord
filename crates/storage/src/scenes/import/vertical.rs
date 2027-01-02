//! The vertical canvas of OBS Studio (ADR-0478).
//!
//! There each canvas has its scenes, and a vertical one often shows a wide
//! one whole, turned or reduced. Here a scene inside another has the size
//! of the canvas it is drawn on, so a wide one would be cut: it is brought
//! as a group of its items instead. And here both canvases show the same
//! scene, each with its own layout: the only vertical scene, when it shows
//! one wide scene, becomes the vertical layout of that one.

use super::{RawBounds, RawContent, RawItem, RawScene};

/// A wide scene: its key, its size and its items.
type Wide = (String, (f64, f64), Vec<RawItem>);

/// Show whole, in the vertical `scenes`, the wide ones they show.
pub(super) fn open_wide_scenes(scenes: &mut [RawScene]) {
    let wide: Vec<Wide> = scenes
        .iter()
        .filter(|scene| !scene.is_tall())
        .map(|scene| (scene.key.clone(), scene.canvas, scene.items.clone()))
        .collect();
    let keys: Vec<String> = scenes.iter().map(|scene| scene.key.clone()).collect();
    // A group holds no other, and a scene in it would be cut.
    let plain = |items: &[RawItem]| {
        items.iter().all(|item| match &item.shows {
            RawContent::Key(key) => !keys.contains(key),
            RawContent::Missing(_) => true,
            RawContent::Group { .. } | RawContent::Whole { .. } => false,
        })
    };
    let tall = scenes.iter_mut().filter(|scene| scene.is_tall());
    for item in tall.flat_map(|scene| &mut scene.items) {
        let RawContent::Key(key) = &item.shows else {
            continue;
        };
        let found = wide.iter().find(|(wide, ..)| wide == key);
        if let Some((key, size, items)) = found.filter(|(.., items)| plain(items)) {
            item.shows = RawContent::Whole {
                key: key.clone(),
                size: *size,
                items: items.clone(),
            };
        }
    }
}

/// The vertical scene and the wide one it is the layout of, by their keys.
pub(super) fn layout_of(scenes: &[RawScene]) -> Option<(String, String)> {
    let mut tall = scenes.iter().filter(|scene| scene.is_tall());
    let (Some(only), None) = (tall.next(), tall.next()) else {
        return None;
    };
    let mut shown = only.items.iter().filter_map(|item| match &item.shows {
        RawContent::Whole { key, .. } if item.visible => Some(key),
        _ => None,
    });
    let wide = shown.next()?;
    let alone = shown.all(|other| other == wide);
    let mut items = scenes.iter().flat_map(|scene| &scene.items);
    let elsewhere =
        items.any(|item| matches!(&item.shows, RawContent::Key(key) if *key == only.key));
    (alone && !elsewhere).then(|| (only.key.clone(), wide.clone()))
}

/// Where the top left corner of what `raw` shows goes, and its scale, once
/// the box it is fitted in is taken away: a group has none.
pub(super) fn without_box(raw: &RawItem, size: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let Some(fitted) = &raw.bounds else {
        let corner = (
            -across(raw.align) * size.0 * raw.scale.0,
            -down(raw.align) * size.1 * raw.scale.1,
        );
        return (moved(raw, corner), raw.scale);
    };
    let scale = scale_in(fitted, size);
    let left = (
        fitted.size.0 - size.0 * scale.0,
        fitted.size.1 - size.1 * scale.1,
    );
    let corner = (
        across(fitted.align) * left.0 - across(raw.align) * fitted.size.0,
        down(fitted.align) * left.1 - down(raw.align) * fitted.size.1,
    );
    (moved(raw, corner), scale)
}

/// `corner`, from the place of `raw`, turned as it is.
fn moved(raw: &RawItem, corner: (f64, f64)) -> (f64, f64) {
    let (sin, cos) = raw.rotation.to_radians().sin_cos();
    (
        raw.position.0 + corner.0 * cos - corner.1 * sin,
        raw.position.1 + corner.0 * sin + corner.1 * cos,
    )
}

/// The scale of what is of `size`, at least one pixel a side, in its box.
fn scale_in(fitted: &RawBounds, size: (f64, f64)) -> (f64, f64) {
    let (width, height) = (fitted.size.0 / size.0, fitted.size.1 / size.1);
    let same = match fitted.kind {
        1 => return (width, height),
        3 => width.max(height),
        4 => width,
        5 => height,
        // Never larger than it is.
        6 => width.min(height).min(1.0),
        _ => width.min(height),
    };
    (same, same)
}

const fn across(align: u64) -> f64 {
    match align & 0b0011 {
        1 => 0.0,
        2 => 1.0,
        _ => 0.5,
    }
}

const fn down(align: u64) -> f64 {
    match align & 0b1100 {
        4 => 0.0,
        8 => 1.0,
        _ => 0.5,
    }
}
