-- Screening job queue for background processing
CREATE TABLE screening_jobs (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    screening_run_id BIGINT REFERENCES screening_runs(id) ON DELETE SET NULL,
    status          TEXT NOT NULL DEFAULT 'pending',  -- pending, running, completed, failed, cancelled
    payload         JSONB NOT NULL,  -- ScreeningRunRequest serialized
    progress        REAL NOT NULL DEFAULT 0.0,       -- 0.0 to 1.0
    current_pair    TEXT,                            -- "objA/objB" being processed
    pairs_total     INTEGER NOT NULL DEFAULT 0,
    pairs_done      INTEGER NOT NULL DEFAULT 0,
    error_summary   TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    started_at      TIMESTAMPTZ,
    completed_at    TIMESTAMPTZ
);

CREATE INDEX screening_jobs_status_idx ON screening_jobs(status);
CREATE INDEX screening_jobs_created_idx ON screening_jobs(created_at DESC);

-- Redis cache keys use pattern: screening:results:{run_id} with TTL
-- No table needed, just documented here for reference.