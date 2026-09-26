//! Bounded broad-phase lookup; final containment and first-match order stay exact.
use crate::interface::renderer::{HitRegion, Point};

const SIDE: usize = 32;
const MAX_REFERENCES: usize = 1_000_000;

pub(super) struct HitIndex {
    origin: Point,
    extent: Point,
    end: Point,
    buckets: Vec<Vec<usize>>,
}

impl HitIndex {
    pub(super) fn build(regions: &[HitRegion]) -> Option<Self> {
        if regions.len() < 64 {
            return None;
        }
        let mut origin = Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut end = Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        for region in regions {
            let b = region.bounds;
            let (right, bottom) = (b.x + b.width, b.y + b.height);
            if ![b.x, b.y, right, bottom].iter().all(|v| v.is_finite()) {
                return None;
            }
            if b.width < 0.0 || b.height < 0.0 {
                continue;
            }
            origin.x = origin.x.min(b.x);
            origin.y = origin.y.min(b.y);
            end.x = end.x.max(right);
            end.y = end.y.max(bottom);
        }
        let extent = Point {
            x: end.x - origin.x,
            y: end.y - origin.y,
        };
        if !extent.x.is_finite() || !extent.y.is_finite() || extent.x <= 0.0 || extent.y <= 0.0 {
            return None;
        }
        let mut result = Self {
            origin,
            extent,
            end,
            buckets: vec![Vec::new(); SIDE * SIDE],
        };
        let budget = regions.len().saturating_mul(SIDE).min(MAX_REFERENCES);
        let mut references = 0usize;
        for (index, region) in regions.iter().enumerate() {
            let b = region.bounds;
            if b.width < 0.0 || b.height < 0.0 {
                continue;
            }
            let (x0, y0) = result.cell(Point { x: b.x, y: b.y });
            let (x1, y1) = result.cell(Point {
                x: b.x + b.width,
                y: b.y + b.height,
            });
            references += (x1 - x0 + 1) * (y1 - y0 + 1);
            if references > budget {
                return None;
            }
            for y in y0..=y1 {
                for x in x0..=x1 {
                    result.buckets[y * SIDE + x].push(index);
                }
            }
        }
        Some(result)
    }

    fn cell(&self, point: Point) -> (usize, usize) {
        let x = (((point.x - self.origin.x) / self.extent.x) * SIDE as f64) as usize;
        let y = (((point.y - self.origin.y) / self.extent.y) * SIDE as f64) as usize;
        (x.min(SIDE - 1), y.min(SIDE - 1))
    }

    fn find(index: Option<&Self>, regions: &[HitRegion], point: Point) -> Option<usize> {
        let Some(index) = index.filter(|_| point.x.is_finite() && point.y.is_finite()) else {
            return regions
                .iter()
                .position(|region| region.bounds.contains(point));
        };
        if point.x < index.origin.x
            || point.y < index.origin.y
            || point.x > index.end.x
            || point.y > index.end.y
        {
            return None;
        }
        let (x, y) = index.cell(point);
        index.buckets[y * SIDE + x]
            .iter()
            .copied()
            .find(|&i| regions[i].bounds.contains(point))
    }

    #[cfg(test)]
    fn hit<'a>(
        index: Option<&Self>,
        regions: &'a [HitRegion],
        point: Point,
    ) -> Option<&'a HitRegion> {
        Self::find(index, regions, point).map(|i| &regions[i])
    }
}

// Frequent geometry updates normally receive only a handful of pointer polls.
// Avoid paying index construction on those snapshots; repeated points cost O(1).
const INDEX_AFTER_MISSES: usize = 128;

#[derive(Default)]
pub(super) struct HitLookup {
    last: Option<(Point, Option<usize>)>,
    misses: usize,
    index: Option<HitIndex>,
}

impl HitLookup {
    pub(super) fn hit<'a>(
        &mut self,
        regions: &'a [HitRegion],
        point: Point,
    ) -> Option<&'a HitRegion> {
        if let Some((previous, found)) = self.last {
            if previous == point {
                return found.map(|i| &regions[i]);
            }
        }
        if self.misses < INDEX_AFTER_MISSES {
            self.misses += 1;
            if self.misses == INDEX_AFTER_MISSES {
                self.index = HitIndex::build(regions);
            }
        }
        let found = HitIndex::find(self.index.as_ref(), regions, point);
        self.last = Some((point, found));
        found.map(|i| &regions[i])
    }
}

#[cfg(test)]
mod tests;
