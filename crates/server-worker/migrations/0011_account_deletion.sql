-- Account deletion (spec section 12.14). NULL: a normal account. Above 0:
-- when a deletion the account asked for takes effect; signing in before
-- then cancels it. -1: deleted, keeping only its public keys.
ALTER TABLE accounts ADD COLUMN deleting_ms INTEGER;
