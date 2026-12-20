-- PAT applicability matrix: one document, replaced wholesale.
CREATE TABLE pat_matrix (
    id         smallint    PRIMARY KEY CHECK (id = 1),
    source     text        NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    data       jsonb       NOT NULL
);
