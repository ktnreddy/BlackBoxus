-- Feedback sent from the apps (spec section 12.6). Not linked to any
-- account, session or IP address; deleted after 180 days.
CREATE TABLE feedback (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  created_ms INTEGER NOT NULL,
  kind TEXT NOT NULL,
  device TEXT NOT NULL,
  message TEXT NOT NULL
);
CREATE INDEX feedback_created ON feedback (created_ms);
