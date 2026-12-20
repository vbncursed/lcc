CREATE TABLE catalog_versions (
    id          bigserial PRIMARY KEY,
    created_at  timestamptz NOT NULL DEFAULT now(),
    source      text NOT NULL,
    active      boolean NOT NULL DEFAULT false,
    form_schema jsonb NOT NULL
);

-- At most one active version.
CREATE UNIQUE INDEX catalog_versions_one_active ON catalog_versions (active) WHERE active;

CREATE TABLE catalog_rows (
    version_id bigint NOT NULL REFERENCES catalog_versions (id),
    table_name text NOT NULL,
    row_no     integer NOT NULL,
    data       jsonb NOT NULL,
    PRIMARY KEY (version_id, table_name, row_no)
);

-- A version is an immutable snapshot: only the `active` flag may change.
CREATE FUNCTION catalog_forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'catalog snapshots are immutable (% on %)', TG_OP, TG_TABLE_NAME
        USING ERRCODE = 'integrity_constraint_violation';
END;
$$;

CREATE TRIGGER catalog_rows_immutable
    BEFORE UPDATE OR DELETE ON catalog_rows
    FOR EACH ROW EXECUTE FUNCTION catalog_forbid_change();

CREATE TRIGGER catalog_rows_no_truncate
    BEFORE TRUNCATE ON catalog_rows
    FOR EACH STATEMENT EXECUTE FUNCTION catalog_forbid_change();

CREATE TRIGGER catalog_versions_no_delete
    BEFORE DELETE ON catalog_versions
    FOR EACH ROW EXECUTE FUNCTION catalog_forbid_change();

CREATE TRIGGER catalog_versions_no_truncate
    BEFORE TRUNCATE ON catalog_versions
    FOR EACH STATEMENT EXECUTE FUNCTION catalog_forbid_change();

CREATE FUNCTION catalog_versions_guard_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id
        OR NEW.created_at IS DISTINCT FROM OLD.created_at
        OR NEW.source IS DISTINCT FROM OLD.source
        OR NEW.form_schema IS DISTINCT FROM OLD.form_schema THEN
        RAISE EXCEPTION 'catalog version % is immutable (only active may change)', OLD.id
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER catalog_versions_guard
    BEFORE UPDATE ON catalog_versions
    FOR EACH ROW EXECUTE FUNCTION catalog_versions_guard_update();
