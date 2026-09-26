use super::*;
use crate::interface::renderer::{Bounds, HitBehavior, HitTestSource};
use crate::renderer::renderable_mascot::RenderableMascot;

fn region(id: usize, x: f64, y: f64, width: f64, height: f64) -> HitRegion {
    HitRegion {
        id: id.to_string(),
        bounds: Bounds {
            x,
            y,
            width,
            height,
        },
        behavior: HitBehavior::Interactive,
        alpha_threshold: Some(30),
        metadata: serde_json::Value::Null,
    }
}

fn compare(regions: &[HitRegion], points: impl IntoIterator<Item = Point>) {
    let index = HitIndex::build(regions);
    for point in points {
        assert_eq!(
            HitIndex::hit(index.as_ref(), regions, point).map(|r| &r.id),
            regions
                .iter()
                .find(|r| r.bounds.contains(point))
                .map(|r| &r.id),
            "{point:?}"
        );
    }
}

#[test]
fn index_preserves_first_match_holes_fractional_edges_and_degenerate_bounds() {
    let mut regions = Vec::new();
    for y in 0..40 {
        for x in 0..40 {
            if (x + y) % 2 == 0 {
                regions.push(region(
                    regions.len(),
                    x as f64 * 0.3 - 2.5,
                    y as f64 * 0.7,
                    0.3,
                    0.7,
                ));
            }
        }
    }
    regions.insert(0, region(99999, 0.0, 0.0, 1.5, 3.2));
    regions.push(region(88888, 2.0, 2.0, 0.0, 0.0));
    regions.push(region(77777, 2.0, 2.0, -1.0, 2.0));
    assert!(HitIndex::build(&regions).is_some());
    let mut points = vec![
        Point {
            x: f64::NAN,
            y: 0.0,
        },
        Point {
            x: f64::INFINITY,
            y: 0.0,
        },
    ];
    for y in -10..300 {
        for x in -30..150 {
            points.push(Point {
                x: x as f64 * 0.1,
                y: y as f64 * 0.1,
            });
        }
    }
    for region in &regions {
        let b = region.bounds;
        for x in [b.x, b.x + b.width] {
            for y in [b.y, b.y + b.height] {
                points.push(Point { x, y });
            }
        }
    }
    compare(&regions, points);
}

#[test]
fn index_falls_back_for_overlapping_or_nonfinite_geometry_and_small_lists() {
    let mut regions = (0..100)
        .map(|i| region(i, 0.0, 0.0, 10.0, 10.0))
        .collect::<Vec<_>>();
    assert!(
        HitIndex::build(&regions).is_none(),
        "overlap must not exceed reference budget"
    );
    compare(
        &regions,
        [Point { x: 5.0, y: 5.0 }, Point { x: 10.0, y: 10.0 }],
    );
    regions[0].bounds.width = f64::INFINITY;
    compare(
        &regions,
        [Point {
            x: f64::INFINITY,
            y: 5.0,
        }],
    );
    assert!(HitIndex::build(&regions[..3]).is_none());
}

#[test]
fn published_geometry_replaces_old_index_and_visibility() {
    let mascot = RenderableMascot::new();
    let regions = (0..100)
        .map(|i| region(i, i as f64, i as f64, 0.5, 0.5))
        .collect::<Vec<_>>();
    mascot.update_state(true, 10, None, regions);
    assert_eq!(
        mascot.hit_test(Point { x: 80.0, y: 80.0 }).unwrap().id,
        "80"
    );
    mascot.update_state(true, 10, None, vec![region(500, -20.0, -20.0, 1.0, 1.0)]);
    assert!(mascot.hit_test(Point { x: 80.0, y: 80.0 }).is_none());
    assert_eq!(
        mascot.hit_test(Point { x: -20.0, y: -20.0 }).unwrap().id,
        "500"
    );
    mascot.update_state(false, 10, None, vec![region(501, -20.0, -20.0, 1.0, 1.0)]);
    assert!(mascot.hit_test(Point { x: -20.0, y: -20.0 }).is_none());
}

#[test]
fn frequent_updates_avoid_builds_and_repeated_points_reuse_exact_results() {
    let regions = (0..1000)
        .map(|i| region(i, i as f64, i as f64, 0.5, 0.5))
        .collect::<Vec<_>>();
    let mut lookup = HitLookup::default();
    for _ in 0..1000 {
        assert_eq!(
            lookup
                .hit(&regions, Point { x: 990.0, y: 990.0 })
                .unwrap()
                .id,
            "990"
        );
    }
    assert_eq!(lookup.misses, 1);
    assert!(lookup.index.is_none());
    for i in 0..7 {
        lookup.hit(
            &regions,
            Point {
                x: i as f64,
                y: i as f64,
            },
        );
    }
    assert!(
        lookup.index.is_none(),
        "seven polls per animation update must not build a grid"
    );
    for i in 0..INDEX_AFTER_MISSES {
        lookup.hit(
            &regions,
            Point {
                x: i as f64,
                y: i as f64,
            },
        );
    }
    assert!(lookup.index.is_some());
    let mut renamed = regions.clone();
    renamed[990].id = "new metadata".into();
    assert_eq!(
        lookup
            .hit(&renamed, Point { x: 990.0, y: 990.0 })
            .unwrap()
            .id,
        "new metadata"
    );
}

#[test]
fn heartbeat_geometry_reuses_lookup_but_returns_latest_metadata() {
    let mascot = RenderableMascot::new();
    let regions = (0..100)
        .map(|i| region(i, i as f64, i as f64, 0.5, 0.5))
        .collect::<Vec<_>>();
    mascot.update_state(true, 10, None, regions.clone());
    let point = Point { x: 80.0, y: 80.0 };
    assert_eq!(mascot.hit_test(point).unwrap().id, "80");
    let mut renamed = regions;
    renamed[80].id = "renamed".into();
    mascot.update_state(true, 11, None, renamed);
    assert_eq!(mascot.hit_test(point).unwrap().id, "renamed");
}

#[test]
#[ignore = "local timing fixture; no wall-clock CI threshold"]
fn native_hit_index_timing() {
    use std::{hint::black_box, time::Instant};
    let mut regions = Vec::new();
    for y in 0..400 {
        for x in 0..400 {
            if (x + y) % 2 == 0 {
                regions.push(region(regions.len(), x as f64, y as f64, 1.0, 1.0));
            }
        }
    }
    let start = Instant::now();
    let index = HitIndex::build(&regions).unwrap();
    let build_ms = start.elapsed().as_secs_f64() * 1000.0;
    let queries = (0..256)
        .map(|i| Point {
            x: ((i * 73) % 400) as f64 + 0.25,
            y: ((i * 127) % 400) as f64 + 0.25,
        })
        .collect::<Vec<_>>();
    compare(&regions, queries.iter().copied());
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..13 {
        for which in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let at = Instant::now();
            for &point in &queries {
                black_box(HitIndex::hit(
                    if which == 0 { None } else { Some(&index) },
                    black_box(&regions),
                    black_box(point),
                ));
            }
            if round > 1 {
                samples[which].push(at.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    for values in &mut samples {
        values.sort_by(f64::total_cmp);
    }
    println!(
        "{}",
        serde_json::json!({"scope":"native Debug synthetic fragmented mask, excludes readback/IPC","regions":regions.len(),"queries":queries.len(),"build_ms":build_ms,"references":index.buckets.iter().map(Vec::len).sum::<usize>(),"previous_p50_ms":samples[0][5],"indexed_p50_ms":samples[1][5]})
    );
}

#[test]
#[ignore = "local timing fixture; no wall-clock CI threshold"]
fn animated_hit_lookup_timing() {
    use std::{hint::black_box, time::Instant};
    let regions = (0..80000)
        .map(|i| region(i, (i % 400) as f64, (i / 400) as f64, 0.5, 0.5))
        .collect::<Vec<_>>();
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..15 {
        for which in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let at = Instant::now();
            for frame in 0..20 {
                let point = Point {
                    x: 350.0,
                    y: 190.0 + frame as f64 * 0.01,
                };
                let mut lookup = HitLookup::default();
                for _ in 0..7 {
                    let result = if which == 0 {
                        HitIndex::hit(None, black_box(&regions), black_box(point))
                    } else {
                        lookup.hit(black_box(&regions), black_box(point))
                    };
                    black_box(result);
                }
                assert!(lookup.index.is_none());
            }
            if round > 1 {
                samples[which].push(at.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }
    for values in &mut samples {
        values.sort_by(f64::total_cmp);
    }
    println!(
        "{}",
        serde_json::json!({"scope":"Debug lookup cost for 20 changing snapshots, seven stationary polls each; excludes common DTO/IPC costs","regions":regions.len(),"previous_p50_ms":samples[0][6],"memoized_p50_ms":samples[1][6]})
    );
}
