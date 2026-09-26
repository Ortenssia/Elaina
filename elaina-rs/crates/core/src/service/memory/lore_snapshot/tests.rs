use super::*;

fn entry() -> LoreEntry {
    LoreEntry {
        key: "cat,魔女".into(),
        value: "fixture".into(),
        is_active: true,
        source: "fixture".into(),
        secondary_keys: String::new(),
        priority: 0,
        insertion_position: "in_context".into(),
        scan_depth: 1,
        scope: "global".into(),
        match_mode: "substring".into(),
        case_sensitive: false,
    }
}

#[test]
fn prepared_rules_match_previous_unicode_regex_and_secondary_behavior() {
    for mode in ["substring", "word", "regex", "exact", "unknown"] {
        for key in [
            "cat,魔女",
            "CAT",
            "",
            ", ,",
            "[invalid",
            "(?-i:CAT)",
            "旅.*途",
            "İ,Σ,ẞ",
        ] {
            for secondary in ["", " , ", "cat", "旅行,魔女", "CAT"] {
                for case_sensitive in [false, true] {
                    let mut entry = entry();
                    entry.match_mode = mode.into();
                    entry.key = key.into();
                    entry.secondary_keys = secondary.into();
                    entry.case_sensitive = case_sensitive;
                    let matcher = LoreMatcher::new(&entry);
                    for text in [
                        "cat",
                        "CAT",
                        "category",
                        "I have a cat",
                        "旅行中的魔女",
                        "旅途",
                        "İΣẞ",
                        "",
                        "   ",
                    ] {
                        assert_eq!(
                            matcher.matches(text, &text.to_lowercase()),
                            super::super::context_builder::is_lore_triggered(&entry, text),
                            "{mode}/{key}/{secondary}/{text}/{case_sensitive}"
                        );
                        let keywords = vec![text.to_owned()];
                        assert_eq!(
                            matcher.matches_keywords(&keywords),
                            super::super::context_builder::is_lore_triggered_by_keywords(
                                &entry, &keywords
                            )
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn concurrent_readers_share_one_load_and_release_preserves_inflight_snapshot() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let cache = Arc::new(LoreCache::default());
    let calls = AtomicUsize::new(0);
    let barrier = std::sync::Barrier::new(8);
    let results = std::thread::scope(|scope| {
        let mut jobs = Vec::new();
        for _ in 0..8 {
            jobs.push(scope.spawn(|| {
                barrier.wait();
                cache
                    .get_or_load(Duration::from_secs(60), || {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Ok(vec![entry()])
                    })
                    .unwrap()
            }));
        }
        jobs.into_iter()
            .map(|job| job.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(results.iter().all(|value| Arc::ptr_eq(value, &results[0])));
    let lifetime = Arc::downgrade(&results[0]);
    assert!(cache.release());
    assert!(!cache.release());
    assert_eq!(results[0].entries[0].value, "fixture");
    drop(results);
    assert!(lifetime.upgrade().is_none());
}

#[test]
fn release_during_slow_refresh_does_not_block_or_repopulate_released_generation() {
    let cache = Arc::new(LoreCache::default());
    let worker_cache = cache.clone();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (finish_tx, finish_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        worker_cache
            .get_or_load(Duration::from_secs(60), || {
                started_tx.send(()).unwrap();
                finish_rx.recv().unwrap();
                Ok(vec![entry()])
            })
            .unwrap()
    });
    started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!cache.release()); // Would deadlock here if refresh held the state lock.
    finish_tx.send(()).unwrap();
    let inflight = worker.join().unwrap();
    assert!(cache.fresh(Duration::from_secs(60)).is_none());
    let new = cache
        .get_or_load(Duration::from_secs(60), || Ok(vec![entry()]))
        .unwrap();
    assert!(!Arc::ptr_eq(&inflight, &new));
    assert_eq!(inflight.entries.len(), 1);
}

#[test]
fn expired_or_failed_refresh_retries_without_publishing_failed_data() {
    let cache = LoreCache::default();
    let first = cache
        .get_or_load(Duration::from_secs(60), || Ok(vec![entry()]))
        .unwrap();
    assert!(cache
        .get_or_load(Duration::ZERO, || Err(crate::AppError::Other(
            "fixture".into()
        )))
        .is_err());
    assert!(Arc::ptr_eq(
        &first,
        &cache.fresh(Duration::from_secs(60)).unwrap()
    ));
    let next = cache.get_or_load(Duration::ZERO, || Ok(vec![])).unwrap();
    assert!(!Arc::ptr_eq(&first, &next));
    assert!(next.entries.is_empty());
}

#[test]
#[ignore = "local timing fixture; no wall-clock CI threshold"]
fn prepared_rule_timing() {
    use std::hint::black_box;
    let entries = (0..512)
        .map(|index| {
            let mut entry = entry();
            entry.key = format!("cat{index},魔女{index}");
            entry.match_mode = "word".into();
            entry
        })
        .collect::<Vec<_>>();
    let snapshot = LoreSnapshot::new(entries.clone());
    let query = "I met cat42 and 魔女17 on the journey";
    let folded = query.to_lowercase();
    let old = || {
        entries
            .iter()
            .filter(|entry| {
                super::super::context_builder::is_lore_triggered(entry, black_box(query))
            })
            .count()
    };
    let current = || {
        snapshot
            .matchers
            .iter()
            .filter(|matcher| matcher.matches(black_box(query), &folded))
            .count()
    };
    assert_eq!(old(), current());
    let mut samples = [Vec::new(), Vec::new()];
    for round in 0..13 {
        for which in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let at = Instant::now();
            black_box(if which == 0 { old() } else { current() });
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
        serde_json::json!({"scope":"512 warm word matchers, Debug, excludes snapshot build and database","samples":11,"previous_p50_ms":samples[0][5],"prepared_p50_ms":samples[1][5]})
    );
}
