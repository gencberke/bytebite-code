CREATE TABLE accounts (
    id TEXT PRIMARY KEY NOT NULL,
    username TEXT NOT NULL UNIQUE,
    password TEXT NOT NULL,
    recovery TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 0,
    language TEXT NOT NULL DEFAULT 'en',
    theme TEXT NOT NULL DEFAULT 'system'
) STRICT;

CREATE TABLE devices (
    account TEXT NOT NULL REFERENCES accounts(id),
    endpoint TEXT PRIMARY KEY NOT NULL,
    host INTEGER NOT NULL,
    label TEXT NOT NULL,
    last_seen INTEGER NOT NULL,
    suspended INTEGER NOT NULL DEFAULT 0,
    forgotten INTEGER NOT NULL DEFAULT 0,
    signed_in INTEGER NOT NULL DEFAULT 1,
    UNIQUE(account, endpoint)
) STRICT;

CREATE TABLE bindings (
    account TEXT NOT NULL,
    host TEXT NOT NULL,
    client TEXT NOT NULL,
    request TEXT NOT NULL UNIQUE,
    scopes TEXT NOT NULL,
    PRIMARY KEY(account, host, client),
    FOREIGN KEY(account, host) REFERENCES devices(account, endpoint),
    FOREIGN KEY(account, client) REFERENCES devices(account, endpoint)
) STRICT;
PRAGMA user_version=1;
