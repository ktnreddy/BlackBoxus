-- Security keys as a second step (spec section 4.9), next to the
-- authenticator app: a public key per key, and nothing that says who made it.
CREATE TABLE security_keys (
  account_id TEXT NOT NULL,
  key_id     TEXT NOT NULL,
  public_key TEXT NOT NULL,
  -- The key's own count of its uses, when it keeps one: a copy of the key
  -- would fall behind.
  uses       INTEGER NOT NULL,
  added_ms   INTEGER NOT NULL,
  PRIMARY KEY (account_id, key_id)
) STRICT;

-- Challenges waiting for a key's answer, each good once and for five
-- minutes. token_hash is the sign-in it is for, '' for adding a key.
CREATE TABLE key_challenges (
  challenge  TEXT PRIMARY KEY,
  account_id TEXT NOT NULL,
  token_hash TEXT NOT NULL,
  at_ms      INTEGER NOT NULL
) STRICT;
CREATE INDEX key_challenges_by_account ON key_challenges (account_id);
