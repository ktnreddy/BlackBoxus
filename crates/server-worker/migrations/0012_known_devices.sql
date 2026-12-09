-- The devices each account has signed in from, to notice a new one
-- (spec section 12.7). A device names itself with a random ID it keeps;
-- only a hash of that ID is stored here, with the platform and app
-- version it first signed in as.
CREATE TABLE known_devices (
  account_id  TEXT NOT NULL,
  device_hash TEXT NOT NULL,
  first_ms    INTEGER NOT NULL,
  PRIMARY KEY (account_id, device_hash)
) STRICT;

-- 1 for a session signed in from a device the account hadn't used
-- before, so its other devices can show a notice about it.
ALTER TABLE sessions ADD COLUMN new_device INTEGER NOT NULL DEFAULT 0;
