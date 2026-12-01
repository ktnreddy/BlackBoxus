-- Attached files (spec section 6.11), encrypted on the uploader's device
-- with a key kept inside the item. Stored in pieces of 256 KiB, so no row
-- comes near D1's size limits.
CREATE TABLE files (
    vault_id TEXT NOT NULL,
    file_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    size INTEGER NOT NULL,
    pieces INTEGER NOT NULL,
    stored INTEGER NOT NULL DEFAULT 0,
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (vault_id, file_id)
);
CREATE INDEX files_account ON files (account_id);
CREATE TABLE file_pieces (
    vault_id TEXT NOT NULL,
    file_id TEXT NOT NULL,
    n INTEGER NOT NULL,
    data TEXT NOT NULL,
    PRIMARY KEY (vault_id, file_id, n)
);
