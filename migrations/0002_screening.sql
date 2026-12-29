CREATE TABLE screening_runs (
    id               BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    started_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at     TIMESTAMPTZ,
    window_start     TIMESTAMPTZ NOT NULL,
    window_end       TIMESTAMPTZ NOT NULL,
    step_seconds     INTEGER NOT NULL,
    threshold_km     DOUBLE PRECISION NOT NULL,
    algorithm_version TEXT NOT NULL,
    frame            TEXT NOT NULL,
    source           TEXT NOT NULL,
    objects_screened INTEGER NOT NULL DEFAULT 0,
    pairs_evaluated  INTEGER NOT NULL DEFAULT 0,
    candidates_found INTEGER NOT NULL DEFAULT 0,
    status           TEXT NOT NULL,
    duration_ms      INTEGER,
    error_summary    TEXT
);

CREATE TABLE conjunction_events (
    id                        BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    screening_run_id          BIGINT NOT NULL REFERENCES screening_runs(id) ON DELETE CASCADE,
    catalog_id_a              BIGINT NOT NULL REFERENCES objects(catalog_id),
    catalog_id_b              BIGINT NOT NULL REFERENCES objects(catalog_id),
    time_of_closest_approach  TIMESTAMPTZ NOT NULL,
    min_separation_km         DOUBLE PRECISION NOT NULL,
    relative_velocity_km_s    DOUBLE PRECISION NOT NULL,
    element_epoch_a           TIMESTAMPTZ NOT NULL,
    element_epoch_b           TIMESTAMPTZ NOT NULL,
    threshold_km              DOUBLE PRECISION NOT NULL,
    algorithm_version         TEXT NOT NULL,
    CHECK (catalog_id_a < catalog_id_b)
);

CREATE INDEX conjunction_events_run_separation_idx
    ON conjunction_events (screening_run_id, min_separation_km);
