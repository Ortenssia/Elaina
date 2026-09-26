use super::*;
use std::{hint::black_box, time::Instant};

fn dense(len: usize, mut seed: u64) -> Vec<f32> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((seed >> 40) as i32 - (1 << 23)) as f32 / (1 << 23) as f32
        })
        .collect()
}

fn same_float(actual: f32, expected: f32) {
    if expected.is_nan() {
        assert!(actual.is_nan());
    } else {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "{actual} != {expected}"
        );
    }
}

#[test]
fn cached_norm_dispatch_matches_original_bits_for_dense_vectors_and_unaligned_tails() {
    for dimension in (0..65).chain([127, 128, 129, 383, 384, 385, 768, 1536]) {
        for offset in 0..8 {
            let left = dense(dimension + offset, 47 + offset as u64);
            let right = dense(dimension + offset, 83 + offset as u64);
            let (left, right) = (&left[offset..], &right[offset..]);
            let query = CosineQuery::new(left, vector_norm(left), 1024);
            let scalar = CosineQuery {
                values: left,
                norm: vector_norm(left),
                dot: dot_scalar,
            };
            let expected = cosine_similarity(left, right);
            same_float(query.score(right, vector_norm(right)), expected);
            same_float(scalar.score(right, vector_norm(right)), expected);
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            if std::is_x86_feature_detected!("avx2") {
                same_float(unsafe { dot_avx2(left, right) }, dot_scalar(left, right));
            }
        }
    }
}

#[test]
fn ordered_reduction_preserves_cancellation_extremes_zeros_and_invalid_dimensions() {
    for pattern in [
        [1.0e10, 1.0, -1.0e10, 1.0],
        [f32::MIN_POSITIVE, 1.0e-20, -1.0e-20, f32::from_bits(1)],
        [f32::MAX, -f32::MAX, 1.0, -1.0],
        [0.0, -0.0, 0.0, -0.0],
        [f32::NAN, 1.0, 2.0, 3.0],
        [f32::INFINITY, -f32::INFINITY, 0.0, 1.0],
    ] {
        let left = pattern.repeat(97);
        for right in [vec![1.0; left.len()], left.clone(), vec![0.0; left.len()]] {
            let query = CosineQuery::new(&left, vector_norm(&left), 1024);
            same_float(
                query.score(&right, vector_norm(&right)),
                cosine_similarity(&left, &right),
            );
        }
        let query = CosineQuery::new(&left, vector_norm(&left), 1024);
        assert_eq!(query.score(&[], 0.0), 0.0);
        assert_eq!(query.score(&[1.0], 1.0), 0.0);
    }
}

#[test]
#[ignore = "standalone optimized timing fixture; no wall-clock CI threshold"]
fn vector_kernel_timing() {
    let dimensions = 384;
    let query = dense(dimensions, 42);
    let scalar = CosineQuery {
        values: &query,
        norm: vector_norm(&query),
        dot: dot_scalar,
    };
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    let avx2 = std::is_x86_feature_detected!("avx2");
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    let avx2 = false;
    for count in [128, 1024, 4096] {
        let prepared = CosineQuery::new(&query, vector_norm(&query), count);
        let simd_selected = avx2 && !cfg!(debug_assertions) && count >= 512;
        let vectors = (0..count)
            .map(|i| dense(dimensions, i as u64 + 200))
            .collect::<Vec<_>>();
        let norms = vectors.iter().map(|v| vector_norm(v)).collect::<Vec<_>>();
        for (vector, &norm) in vectors.iter().zip(&norms) {
            same_float(
                prepared.score(vector, norm),
                cosine_similarity(&query, vector),
            );
        }
        let mut samples = [Vec::new(), Vec::new(), Vec::new()];
        for round in 0..25 {
            for step in 0..3 {
                let variant = (step + round) % 3;
                let at = Instant::now();
                for _ in 0..8 {
                    let mut total = 0.0;
                    for (vector, &norm) in vectors.iter().zip(&norms) {
                        total += match variant {
                            0 => cosine_similarity(black_box(&query), black_box(vector)),
                            1 => scalar.score(black_box(vector), black_box(norm)),
                            _ => prepared.score(black_box(vector), black_box(norm)),
                        };
                    }
                    black_box(total);
                }
                if round >= 4 {
                    samples[variant].push(at.elapsed().as_secs_f64() * 1000.0 / 8.0);
                }
            }
        }
        for values in &mut samples {
            values.sort_by(f64::total_cmp);
        }
        println!("{{\"entries\":{count},\"dimensions\":{dimensions},\"avx2_available\":{avx2},\"simd_selected\":{simd_selected},\"samples\":21,\"original_p50_ms\":{},\"cached_scalar_p50_ms\":{},\"cached_dispatch_p50_ms\":{}}}", samples[0][10], samples[1][10], samples[2][10]);
    }
}
