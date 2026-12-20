-- One row per (assessment, number); each number is pinned to a catalog
-- version. The calculation result is never stored.
CREATE TABLE assessments (
    id              uuid NOT NULL,
    number          integer NOT NULL CHECK (number >= 1),
    owner_id        uuid NOT NULL,
    title           text NOT NULL,
    catalog_version bigint NOT NULL,
    params          jsonb NOT NULL,
    passport        jsonb NOT NULL,
    status          text NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (id, number)
);

CREATE INDEX assessments_owner ON assessments (owner_id, created_at DESC);
