-- What the rider has left as it is of what another platform has: a figure of his, or a ride
-- that is only there. `difference` names it and `mark` says what was there when he did: it
-- is asked about again once that is something else. Kept under the account.
CREATE TABLE left_alone (
    account TEXT NOT NULL,
    difference TEXT NOT NULL,
    mark TEXT NOT NULL,
    left_ms INTEGER NOT NULL,
    PRIMARY KEY (account, difference)
) STRICT, WITHOUT ROWID;
