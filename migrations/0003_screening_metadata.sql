-- Screening result provenance: whether the event list hit its storage cap, and
-- whether both objects share one GP element set (e.g. docked spacecraft).
ALTER TABLE screening_runs
    ADD COLUMN IF NOT EXISTS events_truncated BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE conjunction_events
    ADD COLUMN IF NOT EXISTS shared_elements BOOLEAN NOT NULL DEFAULT false;
