-- Metadata is kept forever; the file blob lives in its own table so that lists
-- and statistics never read it and cleanup only deletes blobs.
CREATE TABLE downloads (
    id              uuid PRIMARY KEY,
    user_id         uuid NOT NULL,
    user_email      text NOT NULL,
    created_at      timestamptz NOT NULL DEFAULT now(),
    catalog_version text NOT NULL,
    params          jsonb NOT NULL,
    file_name       text NOT NULL,
    size_bytes      bigint NOT NULL,
    file_expires_at timestamptz NOT NULL
);

CREATE INDEX downloads_created ON downloads (created_at DESC, id);
CREATE INDEX downloads_user ON downloads (user_id, created_at DESC);

CREATE TABLE download_files (
    download_id uuid PRIMARY KEY REFERENCES downloads (id) ON DELETE CASCADE,
    data        bytea NOT NULL
);
