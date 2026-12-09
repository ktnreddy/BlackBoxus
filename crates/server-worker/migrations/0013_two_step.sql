-- Two-step login (spec section 4.9) and the sign-in history (4.10).

-- The authenticator secret (base64url) and the last code step accepted,
-- so no code works twice. NULL when two-step login is off.
ALTER TABLE accounts ADD COLUMN two_step TEXT;
ALTER TABLE accounts ADD COLUMN two_step_last INTEGER;

-- One-time backup codes, as SHA-256 hex; each is deleted when used.
CREATE TABLE two_step_backup (
  account_id TEXT NOT NULL,
  code_hash  TEXT NOT NULL,
  PRIMARY KEY (account_id, code_hash)
) STRICT;

-- 1 for a session that still needs its code: it can do nothing else.
-- device_hash is the signing-in device (known_devices), to remember that
-- it passed.
ALTER TABLE sessions ADD COLUMN two_step_pending INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sessions ADD COLUMN device_hash TEXT;

-- When the device last passed two-step login.
ALTER TABLE known_devices ADD COLUMN two_step_ms INTEGER NOT NULL DEFAULT 0;

-- Recent sign-ins and failed attempts, newest kept (at most 100 per
-- account, 90 days). outcome: 0 signed in, 1 signed in on a new device,
-- 2 wrong password, 3 wrong two-step code.
CREATE TABLE sign_in_log (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  account_id TEXT NOT NULL,
  at_ms      INTEGER NOT NULL,
  device     TEXT NOT NULL,
  outcome    INTEGER NOT NULL
) STRICT;
CREATE INDEX sign_in_log_by_account ON sign_in_log (account_id, at_ms);
