-- Small values the server keeps for a while, such as the latest published
-- version of the apps, so GitHub is asked at most once an hour.
CREATE TABLE kept (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_ms INTEGER NOT NULL
);
