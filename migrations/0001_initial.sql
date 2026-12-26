CREATE EXTENSION IF NOT EXISTS postgis;

CREATE TABLE objects (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    catalog_id  BIGINT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    object_type TEXT,
    source      TEXT NOT NULL
);

-- History is kept: one row per (object, epoch, source).
CREATE TABLE orbital_elements (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    object_id    BIGINT NOT NULL REFERENCES objects(id),
    epoch        TIMESTAMPTZ NOT NULL,
    source       TEXT NOT NULL,
    retrieved_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    elements     JSONB NOT NULL,
    UNIQUE (object_id, epoch, source)
);

CREATE TABLE ingestion_runs (
    id            BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    provider      TEXT NOT NULL,
    started_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    completed_at  TIMESTAMPTZ,
    fetched       INTEGER NOT NULL DEFAULT 0,
    accepted      INTEGER NOT NULL DEFAULT 0,
    rejected      INTEGER NOT NULL DEFAULT 0,
    updated       INTEGER NOT NULL DEFAULT 0,
    status        TEXT NOT NULL,
    error_summary TEXT
);
