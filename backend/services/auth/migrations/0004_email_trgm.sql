-- Trigram index for the admin user search (email ILIKE '%q%').
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE INDEX users_email_trgm ON users USING gin ((email::text) gin_trgm_ops);
