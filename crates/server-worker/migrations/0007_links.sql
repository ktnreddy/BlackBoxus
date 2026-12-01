-- Share links (spec section 6.10): one item's chosen fields, encrypted on
-- the sender's device with a key the server never sees. Deleted when they
-- run out of views, and by the daily cleanup once they expire.
CREATE TABLE links (
    id TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    sealed TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL,
    max_views INTEGER NOT NULL,
    views INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX links_account ON links (account_id);
CREATE INDEX links_expires ON links (expires_ms);
