-- calc keeps the catalog version as int64; the journal stored it as text.
ALTER TABLE downloads ALTER COLUMN catalog_version TYPE bigint USING catalog_version::bigint;
