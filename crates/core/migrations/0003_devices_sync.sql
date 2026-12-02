-- Devices paired with this PC (Android POS tablet, manager phone) and the operations they sent.
-- The PC's identity (`server_id`, `devices`) belongs to the machine, not to the data: backup import and data
-- reset keep it (see services/backup.rs). Device ids are therefore plain integers, not foreign keys, in tables
-- that an import replaces.
CREATE TABLE devices (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  role TEXT NOT NULL CHECK(role IN ('pos','manager')),
  token_hash TEXT NOT NULL UNIQUE,
  app_version TEXT,
  paired_at INTEGER NOT NULL,
  last_seen_at INTEGER,
  revoked_at INTEGER
);

-- One row per operation UUID a device sent, so a retried operation is never applied twice.
CREATE TABLE sync_ops (
  uuid TEXT PRIMARY KEY,
  device_id INTEGER NOT NULL,
  kind TEXT NOT NULL,
  status TEXT NOT NULL CHECK(status IN ('applied','rejected')),
  error TEXT,
  result_id INTEGER,
  received_at INTEGER NOT NULL
);
CREATE INDEX idx_sync_ops_device ON sync_ops(device_id, received_at);

-- Shifts and sales created on the tablet keep their client UUID so later operations can reference them.
ALTER TABLE shifts ADD COLUMN uuid TEXT;
ALTER TABLE shifts ADD COLUMN device_id INTEGER;
CREATE UNIQUE INDEX idx_shifts_uuid ON shifts(uuid);
-- Every shift has a uuid, so a tablet paired while a PC-opened shift is still open can sell in it and close it.
UPDATE shifts SET uuid = lower(hex(randomblob(16)));
ALTER TABLE sales ADD COLUMN uuid TEXT;
ALTER TABLE sales ADD COLUMN device_id INTEGER;
CREATE UNIQUE INDEX idx_sales_uuid ON sales(uuid);

-- server_id: this PC, generated once. db_epoch: changes whenever the data is replaced, so devices drop their cache.
INSERT OR IGNORE INTO settings (key, value) VALUES ('server_id', lower(hex(randomblob(16))));
INSERT OR IGNORE INTO settings (key, value) VALUES ('db_epoch', lower(hex(randomblob(16))));
