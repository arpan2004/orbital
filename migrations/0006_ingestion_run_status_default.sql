-- ingest_gp inserts a run row with only provider, then sets status on completion.
ALTER TABLE ingestion_runs
    ALTER COLUMN status SET DEFAULT 'running';
