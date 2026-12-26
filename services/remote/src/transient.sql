-- One directory process owns the database. Restart discards all authority to
-- route and all outstanding challenges. Stored grants still need fresh proofs.
CREATE TEMP TABLE tokens (
    digest TEXT PRIMARY KEY NOT NULL,
    account TEXT NOT NULL,
    endpoint TEXT,
    expires INTEGER NOT NULL,
    companion TEXT
) STRICT;
CREATE INDEX temp.tokens_account ON tokens(account,endpoint);

CREATE TEMP TABLE challenges (
    challenge TEXT PRIMARY KEY NOT NULL,
    account TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    host INTEGER NOT NULL,
    enrollment TEXT,
    expires INTEGER NOT NULL
) STRICT;
CREATE TEMP TABLE leases (
    endpoint TEXT PRIMARY KEY NOT NULL,
    expires INTEGER NOT NULL,
    seen INTEGER NOT NULL
) STRICT;
-- Expiry, logout, suspension and account recovery retire a lease. Flush the
-- exact last proof time then, instead of doing a disk sync on every renewal.
CREATE TEMP TRIGGER persist_last_proof AFTER DELETE ON leases BEGIN
    UPDATE devices SET last_seen=OLD.seen
    WHERE endpoint=OLD.endpoint AND last_seen<OLD.seen;
END;
CREATE TEMP TABLE invitations (
    account TEXT NOT NULL,
    host TEXT PRIMARY KEY NOT NULL,
    digest TEXT UNIQUE NOT NULL,
    expires INTEGER NOT NULL
) STRICT;
CREATE TEMP TABLE pending (
    account TEXT NOT NULL,
    host TEXT NOT NULL,
    client TEXT NOT NULL,
    request TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL,
    expires INTEGER NOT NULL,
    PRIMARY KEY(account,host,client)
) STRICT;

CREATE TEMP TABLE google_flows (
    poll TEXT PRIMARY KEY NOT NULL,
    state TEXT UNIQUE,
    nonce TEXT,
    verifier TEXT,
    account TEXT,
    endpoint TEXT,
    expires INTEGER NOT NULL,
    subject TEXT,
    confirmation TEXT,
    attempts INTEGER NOT NULL DEFAULT 0
) STRICT;

-- Expiry checks are on the per-request path. Seek only expired rows even
-- when many other accounts have active endpoints.
CREATE INDEX temp.tokens_expiry ON tokens(expires);
CREATE INDEX temp.challenges_expiry ON challenges(expires);
CREATE INDEX temp.leases_expiry ON leases(expires);
CREATE INDEX temp.invitations_expiry ON invitations(expires);
CREATE INDEX temp.pending_expiry ON pending(expires);
