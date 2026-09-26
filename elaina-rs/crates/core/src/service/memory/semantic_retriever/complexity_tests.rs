use super::*;
use std::hint::black_box;
use std::time::Instant;

fn lore(index: usize) -> LoreEntry {
    LoreEntry {
        key: format!("lore-{index}"),
        value: "A deterministic world-book entry with retained context. ".repeat(32),
        is_active: true,
        source: "fixture".into(),
        secondary_keys: String::new(),
        priority: (index % 7) as i32,
        insertion_position: "in_context".into(),
        scan_depth: 0,
        scope: "global".into(),
        match_mode: "substring".into(),
        case_sensitive: false,
    }
}

// Frozen pre-optimization scorer: compare all returned fields and float bits,
// including the original stable ordering of equal similarities.
fn previous_score<E: AsRef<[f32]>>(
    entries: &[LoreEntry],
    embeddings: &[E],
    limit: usize,
    threshold: f32,
    best_margin: Option<f32>,
) -> Vec<ScoredLoreEntry> {
    let query = embeddings[0].as_ref();
    let mut scored = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let vector = embeddings[index + 1].as_ref();
        if vector.is_empty() {
            continue;
        }
        let similarity = cosine_similarity(query, vector);
        if similarity > threshold {
            scored.push((entry.clone(), similarity));
        }
    }
    if let Some(margin) = best_margin {
        if let Some(best) = scored.iter().map(|(_, score)| *score).reduce(f32::max) {
            scored.retain(|(_, score)| *score >= best - margin);
        }
    }
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    scored
        .into_iter()
        .take(limit)
        .map(|(entry, similarity)| ScoredLoreEntry { entry, similarity })
        .collect()
}

fn assert_same(actual: &[ScoredLoreEntry], expected: &[ScoredLoreEntry]) {
    assert_eq!(actual.len(), expected.len());
    for (actual, expected) in actual.iter().zip(expected) {
        assert_eq!(
            serde_json::to_value(&actual.entry).unwrap(),
            serde_json::to_value(&expected.entry).unwrap()
        );
        assert_eq!(actual.similarity.to_bits(), expected.similarity.to_bits());
    }
}

#[test]
fn shared_cache_preserves_fifo_refresh_release_and_reader_lifetime() {
    let mut cache = BoundedEmbeddingCache::new(2);
    cache.insert("first".into(), vec![1.0, 2.0].into());
    let original = cache.get("first").unwrap();
    assert!(Arc::ptr_eq(
        &original.values,
        &cache.get("first").unwrap().values
    ));
    let original_lifetime = Arc::downgrade(&original.values);

    cache.insert("second".into(), vec![3.0, 4.0].into());
    cache.insert("first".into(), vec![5.0, 6.0].into());
    assert_eq!(&*original, &[1.0, 2.0]);
    assert_eq!(&*cache.get("first").unwrap(), &[5.0, 6.0]);
    cache.insert("third".into(), vec![7.0, 8.0].into());
    assert!(
        cache.get("first").is_none(),
        "refresh must not change FIFO order"
    );
    let in_flight = cache.get("second").unwrap();
    let in_flight_lifetime = Arc::downgrade(&in_flight.values);
    assert_eq!(cache.release(), 2);
    assert_eq!(cache.release(), 0);
    assert!(cache.get("second").is_none());
    assert_eq!(&*in_flight, &[3.0, 4.0]);
    assert_eq!(in_flight.norm, 5.0);
    // The public single-embedding API still returns a separately owned Vec.
    let mut owned = in_flight.to_vec();
    owned[0] = 99.0;
    assert_eq!(&*in_flight, &[3.0, 4.0]);
    assert_eq!(in_flight.norm, 5.0);
    drop(in_flight);
    drop(original);
    assert!(in_flight_lifetime.upgrade().is_none());
    assert!(original_lifetime.upgrade().is_none());

    let mut minimum = BoundedEmbeddingCache::new(0);
    minimum.insert("one".into(), vec![1.0].into());
    minimum.insert("two".into(), vec![2.0].into());
    assert!(minimum.get("one").is_none());
    assert_eq!(minimum.release(), 1);
}

#[test]
fn ranking_preserves_ties_thresholds_margins_and_degenerate_vectors() {
    let vectors = vec![
        vec![1.0, 0.0], // query
        vec![0.88, 0.475],
        vec![0.88, 0.475],
        vec![1.0, 0.0],
        vec![0.80, 0.60],
        vec![1.0, 0.0],
        vec![0.0, 0.0],
        vec![],
        vec![1.0],
        vec![f32::NAN, 0.0],
        vec![f32::INFINITY, 0.0],
        vec![-1.0, 0.0],
        vec![0.0, 1.0],
    ];
    let entries: Vec<_> = (0..vectors.len() - 1).map(lore).collect();
    for count in 0..=entries.len() {
        for limit in [0, 1, 2, 5, 10, 100] {
            for threshold in [-1.1, 0.0, 0.70, 0.83, 1.0, f32::NAN] {
                for margin in [None, Some(0.04), Some(0.0), Some(-0.1), Some(f32::NAN)] {
                    assert_same(
                        &score_lore_embeddings(
                            &entries[..count],
                            &vectors[..count + 1],
                            limit,
                            threshold,
                            margin,
                        ),
                        &previous_score(
                            &entries[..count],
                            &vectors[..count + 1],
                            limit,
                            threshold,
                            margin,
                        ),
                    );
                }
            }
        }
    }
}

fn fixture(count: usize, dimensions: usize) -> (Vec<LoreEntry>, Vec<Vec<f32>>) {
    let entries = (0..count).map(lore).collect();
    let mut query = vec![0.0; dimensions];
    query[0] = 1.0;
    let mut vectors = vec![query];
    for index in 0..count {
        let similarity = 0.70 + ((index * 37) % 101) as f32 * 0.0029;
        let mut vector = vec![0.0; dimensions];
        vector[0] = similarity;
        vector[1] = (1.0 - similarity * similarity).sqrt();
        vectors.push(vector);
    }
    (entries, vectors)
}

#[test]
fn ranking_matches_full_sort_across_candidate_sizes_and_input_orders() {
    for count in [1, 17, 128, 1024] {
        let (mut entries, mut vectors) = fixture(count, 8);
        for _ in 0..2 {
            for limit in [0, 1, 10, 33, 2048] {
                for margin in [None, Some(LOCAL_E5_BEST_MARGIN)] {
                    assert_same(
                        &score_lore_embeddings(
                            &entries,
                            &vectors,
                            limit,
                            LOCAL_E5_THRESHOLD,
                            margin,
                        ),
                        &previous_score(&entries, &vectors, limit, LOCAL_E5_THRESHOLD, margin),
                    );
                }
            }
            entries.reverse();
            vectors[1..].reverse();
        }
    }
}

#[test]
fn cached_norm_ranking_preserves_dense_vectors_and_adjacent_float_cutoffs() {
    let mut seed = 77u64;
    let mut random = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((seed >> 40) as i32 - (1 << 23)) as f32 / (1 << 23) as f32
    };
    let query = (0..384).map(|_| random()).collect::<Vec<_>>();
    let mut vectors = vec![query.clone()];
    for index in 0..257 {
        if index > 0 && index % 31 == 0 {
            vectors.push(vectors[index].clone());
        } else {
            let noise = 0.2 + (index % 23) as f32 * 0.055;
            vectors.push(query.iter().map(|&q| q + noise * random()).collect());
        }
    }
    let cached = vectors
        .iter()
        .cloned()
        .map(SharedEmbedding::from)
        .collect::<Vec<_>>();
    let entries = (0..257).map(lore).collect::<Vec<_>>();
    let boundary = cosine_similarity(&query, &vectors[18]);
    for threshold in [
        0.70,
        0.83,
        boundary,
        f32::from_bits(boundary.to_bits() - 1),
        f32::from_bits(boundary.to_bits() + 1),
    ] {
        for limit in [0, 1, 10, 256, 600] {
            for margin in [None, Some(0.04), Some(0.0)] {
                assert_same(
                    &score_lore_embeddings(&entries, &cached, limit, threshold, margin),
                    &previous_score(&entries, &vectors, limit, threshold, margin),
                );
            }
        }
    }
}

fn percentiles(samples: &mut [f64]) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    (
        samples[samples.len() / 2],
        samples[(samples.len() * 95).div_ceil(100) - 1],
    )
}

#[test]
#[ignore = "explicit database-free paired cache/scoring complexity benchmark"]
fn compare_cache_and_scoring_complexity() {
    for count in [128, 1024, 4096] {
        let (entries, vectors) = fixture(count, 384);
        let retriever = SemanticMemoryRetriever::new();
        let mut previous = HashMap::new();
        let keys: Vec<_> = (0..count).map(|index| format!("fixture-{index}")).collect();
        for (key, vector) in keys.iter().zip(&vectors[1..]) {
            previous.insert(key.clone(), vector.clone());
            retriever.cache_put(key.clone(), vector.clone().into());
        }
        let previous = RwLock::new(previous);
        let shared_vectors = vectors
            .iter()
            .cloned()
            .map(SharedEmbedding::from)
            .collect::<Vec<_>>();
        let mut cache_samples = [Vec::new(), Vec::new()];
        let mut score_samples = [Vec::new(), Vec::new()];
        assert_same(
            &score_lore_embeddings(
                &entries,
                &shared_vectors,
                10,
                LOCAL_E5_THRESHOLD,
                Some(LOCAL_E5_BEST_MARGIN),
            ),
            &previous_score(
                &entries,
                &vectors,
                10,
                LOCAL_E5_THRESHOLD,
                Some(LOCAL_E5_BEST_MARGIN),
            ),
        );
        for round in 0..25 {
            for variant in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                let started = Instant::now();
                for _ in 0..8 {
                    for key in &keys {
                        if variant == 0 {
                            black_box(previous.read().unwrap().get(key).cloned().unwrap());
                        } else {
                            black_box(retriever.cache_get(key).unwrap());
                        }
                    }
                }
                let elapsed = started.elapsed().as_secs_f64() * 1000.0 / 8.0;
                if round >= 4 {
                    cache_samples[variant].push(elapsed);
                }
                let started = Instant::now();
                for _ in 0..3 {
                    if variant == 0 {
                        black_box(previous_score(
                            black_box(&entries),
                            black_box(&vectors),
                            10,
                            LOCAL_E5_THRESHOLD,
                            Some(LOCAL_E5_BEST_MARGIN),
                        ));
                    } else {
                        black_box(score_lore_embeddings(
                            black_box(&entries),
                            black_box(&shared_vectors),
                            10,
                            LOCAL_E5_THRESHOLD,
                            Some(LOCAL_E5_BEST_MARGIN),
                        ));
                    }
                }
                let elapsed = started.elapsed().as_secs_f64() * 1000.0 / 3.0;
                if round >= 4 {
                    score_samples[variant].push(elapsed);
                }
            }
        }
        eprintln!("SEMANTIC_COMPLEXITY entries={count} dimensions=384 limit=10 samples=21 cache_old_p50_p95_ms={:?} cache_current_p50_p95_ms={:?} scoring_old_p50_p95_ms={:?} scoring_current_p50_p95_ms={:?}",
            percentiles(&mut cache_samples[0]), percentiles(&mut cache_samples[1]),
            percentiles(&mut score_samples[0]), percentiles(&mut score_samples[1]));
    }
}
