-- Rows may only be inserted into a version created by the SAME transaction.
-- Once the creating transaction ends, the snapshot is sealed against INSERT
-- (UPDATE/DELETE/TRUNCATE were already blocked by 0001).
--
-- Each version records the id of its creating transaction. A BEFORE INSERT
-- trigger on catalog_rows compares it with txid_current(). This is preferred
-- over comparing the row's system column xmin, because xmin changes whenever
-- the version row is UPDATEd (e.g. toggling `active`), which would let a
-- transaction that merely re-activates an old version append rows to it.
ALTER TABLE catalog_versions
    ADD COLUMN created_txid bigint NOT NULL DEFAULT txid_current();

CREATE FUNCTION catalog_rows_guard_insert() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM catalog_versions
        WHERE id = NEW.version_id AND created_txid = txid_current()
    ) THEN
        RAISE EXCEPTION 'catalog version % is immutable (INSERT on catalog_rows)', NEW.version_id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER catalog_rows_insert_guard
    BEFORE INSERT ON catalog_rows
    FOR EACH ROW EXECUTE FUNCTION catalog_rows_guard_insert();

-- created_txid is part of the immutable version identity.
CREATE OR REPLACE FUNCTION catalog_versions_guard_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
        OR NEW.source IS DISTINCT FROM OLD.source
        OR NEW.form_schema IS DISTINCT FROM OLD.form_schema
        OR NEW.created_txid IS DISTINCT FROM OLD.created_txid THEN
        RAISE EXCEPTION 'catalog version % is immutable (only active may change)', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;
