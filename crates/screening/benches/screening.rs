//! Criterion benchmarks for screening performance.

use chrono::{DateTime, Duration, Utc};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use orbital_core::{CatalogId, Frame, StateVector};
use propagation::PropagationError;
use screening::{
    ElementSummary, ScreeningConfig, screen_catalog, screen_catalog_parallel, screen_pair,
};
use std::collections::HashMap;
use std::hint::black_box;

/// Linear-motion propagator for exact, predictable closest approaches.
struct LinearPropagator {
    epoch: DateTime<Utc>,
    trajectories: HashMap<CatalogId, ([f64; 3], [f64; 3])>,
}

impl propagation::Propagator for LinearPropagator {
    fn propagate(
        &self,
        object: CatalogId,
        time: DateTime<Utc>,
    ) -> Result<StateVector, PropagationError> {
        let &(pos, vel) = self
            .trajectories
            .get(&object)
            .ok_or(PropagationError::UnknownObject(object.0))?;
        let dt = (time - self.epoch).num_milliseconds() as f64 / 1000.0;
        Ok(StateVector {
            position_km: [
                pos[0] + vel[0] * dt,
                pos[1] + vel[1] * dt,
                pos[2] + vel[2] * dt,
            ],
            velocity_km_s: vel,
            frame: Frame::Teme,
            time,
            element_epoch: self.epoch,
        })
    }
}

fn config(window_seconds: i64, step_seconds: i64, threshold_km: f64) -> ScreeningConfig {
    #[allow(clippy::expect_used)]
    let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")
        .expect("valid test date")
        .with_timezone(&Utc);
    ScreeningConfig {
        start_utc: epoch,
        end_utc: epoch + Duration::seconds(window_seconds),
        step_seconds,
        threshold_km,
        refine_tolerance_ms: 10,
    }
}

fn make_propagator(n_objects: usize, spread_km: f64) -> LinearPropagator {
    #[allow(clippy::expect_used)]
    let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")
        .expect("valid test date")
        .with_timezone(&Utc);
    let mut trajectories = HashMap::new();
    for i in 0..n_objects {
        let id = CatalogId(i as u64 + 1);
        // Spread objects in a grid pattern
        let row = (i as f64 / 10.0).floor() * spread_km;
        let col = (i as f64 % 10.0) * spread_km;
        trajectories.insert(id, ([row, col, 0.0], [1.0, 0.5, 0.0]));
    }
    LinearPropagator {
        epoch,
        trajectories,
    }
}

fn bench_screen_pair(c: &mut Criterion) {
    let mut group = c.benchmark_group("screen_pair");
    #[allow(clippy::expect_used)]
    let epoch = DateTime::parse_from_rfc3339("2026-12-29T00:00:00Z")
        .expect("valid test date")
        .with_timezone(&Utc);
    let propagator = LinearPropagator {
        epoch,
        trajectories: HashMap::from([
            (CatalogId(1), ([0.0, 0.0, 0.0], [2.0, 0.0, 0.0])),
            (CatalogId(2), ([200.0, 4.0, 0.0], [-3.0, 0.0, 0.0])),
        ]),
    };
    let cfg = ScreeningConfig {
        start_utc: epoch,
        end_utc: epoch + Duration::seconds(600),
        step_seconds: 10,
        threshold_km: 10.0,
        refine_tolerance_ms: 10,
    };

    group.bench_function("single_pair", |b| {
        b.iter(|| black_box(screen_pair(&propagator, CatalogId(1), CatalogId(2), &cfg)))
    });
    group.finish();
}

fn bench_screen_catalog(c: &mut Criterion) {
    let mut group = c.benchmark_group("screen_catalog");

    for n_objects in [5, 10, 20, 50, 100] {
        let propagator = make_propagator(n_objects, 100.0);
        let cfg = config(600, 10, 50.0);

        group.bench_with_input(
            BenchmarkId::new("sequential", n_objects),
            &n_objects,
            |b, _| {
                b.iter(|| {
                    let ids: Vec<CatalogId> = (1..=n_objects as u64).map(CatalogId).collect();
                    black_box(screen_catalog(&propagator, &ids, &cfg))
                })
            },
        );
    }
    group.finish();
}

fn bench_screen_catalog_parallel(c: &mut Criterion) {
    let mut group = c.benchmark_group("screen_catalog_parallel");

    for n_objects in [5, 10, 20, 50, 100] {
        let propagator = make_propagator(n_objects, 100.0);
        let cfg = config(600, 10, 50.0);

        let ids: Vec<CatalogId> = (1..=n_objects as u64).map(CatalogId).collect();
        let summaries: HashMap<CatalogId, ElementSummary> = ids
            .iter()
            .map(|&id| {
                (
                    id,
                    ElementSummary {
                        catalog_id: id,
                        semi_major_axis_km: 6800.0 + (id.0 as f64 * 10.0),
                        eccentricity: 0.001,
                        inclination_deg: 51.6,
                        raan_deg: 0.0,
                        arg_perigee_deg: 0.0,
                        mean_anomaly_deg: 0.0,
                        epoch: Utc::now(),
                    },
                )
            })
            .collect();

        group.bench_with_input(
            BenchmarkId::new("parallel", n_objects),
            &n_objects,
            |b, _| {
                b.iter(|| black_box(screen_catalog_parallel(&propagator, &ids, &cfg, &summaries)))
            },
        );
    }
    group.finish();
}

fn bench_coarse_filter(c: &mut Criterion) {
    let mut group = c.benchmark_group("coarse_filter");

    let a = ElementSummary {
        catalog_id: CatalogId(1),
        semi_major_axis_km: 6800.0,
        eccentricity: 0.001,
        inclination_deg: 51.6,
        raan_deg: 0.0,
        arg_perigee_deg: 0.0,
        mean_anomaly_deg: 0.0,
        epoch: Utc::now(),
    };

    for n_pairs in [100, 1000, 10000] {
        let pairs: Vec<(ElementSummary, ElementSummary)> = (0..n_pairs)
            .map(|i| {
                (
                    a,
                    ElementSummary {
                        catalog_id: CatalogId(i as u64 + 2),
                        semi_major_axis_km: 6800.0 + (i as f64 % 10.0) * 10.0,
                        eccentricity: 0.001,
                        inclination_deg: 51.6 + (i as f64 % 5.0) * 0.1,
                        raan_deg: (i as f64 % 36.0) * 10.0,
                        arg_perigee_deg: 0.0,
                        mean_anomaly_deg: 0.0,
                        epoch: Utc::now(),
                    },
                )
            })
            .collect();

        group.bench_with_input(BenchmarkId::new("filter", n_pairs), &pairs, |b, pairs| {
            b.iter(|| {
                for (a, b) in pairs {
                    black_box(screening::coarse_pair_filter(a, b, 100.0));
                }
            })
        });
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_screen_pair,
    bench_screen_catalog,
    bench_screen_catalog_parallel,
    bench_coarse_filter
);
criterion_main!(benches);
