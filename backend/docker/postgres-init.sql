-- Runs once, when the postgres data volume is first initialised.
-- One database per service; the superuser (POSTGRES_USER) owns them all.
CREATE DATABASE auth;
CREATE DATABASE assessments;
CREATE DATABASE catalog;
CREATE DATABASE downloads;
