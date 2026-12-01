-- What each session signed in with, from its app's User-Agent: only the
-- platform and the app's version, such as "Android · BlackBoxus 0.3.0",
-- so the account can list its signed-in devices (spec section 12.7).
ALTER TABLE sessions ADD COLUMN device TEXT NOT NULL DEFAULT '';
