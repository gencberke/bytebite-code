CREATE TABLE vapid (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    secret TEXT NOT NULL
) STRICT;

CREATE TABLE subscriptions (
    account TEXT NOT NULL,
    client TEXT PRIMARY KEY NOT NULL,
    endpoint TEXT NOT NULL UNIQUE,
    p256dh TEXT NOT NULL,
    auth TEXT NOT NULL,
    FOREIGN KEY(account,client) REFERENCES devices(account,endpoint)
) STRICT;

-- Delivery receipts stay until expiry so duplicate host events coalesce.
CREATE TABLE notifications (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account TEXT NOT NULL,
    host TEXT NOT NULL,
    client TEXT NOT NULL REFERENCES subscriptions(client) ON DELETE CASCADE,
    event TEXT NOT NULL,
    payload TEXT NOT NULL,
    due INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    UNIQUE(account,host,client,event),
    FOREIGN KEY(account,host,client) REFERENCES bindings(account,host,client) ON DELETE CASCADE
) STRICT;
CREATE INDEX notification_schedule ON notifications(due);

CREATE TRIGGER cleanup_signed_out AFTER UPDATE OF signed_in ON devices
WHEN NEW.signed_in=0
BEGIN
    DELETE FROM subscriptions WHERE client=NEW.endpoint;
    DELETE FROM notifications WHERE host=NEW.endpoint;
END;
PRAGMA user_version=2;
