CREATE TABLE IF NOT EXISTS account_attendance_gifts (
    id SERIAL PRIMARY KEY,
    user_id INT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day_number SMALLINT NOT NULL,
    item_code VARCHAR NOT NULL,
    item_ref_id INT NOT NULL,
    amount SMALLINT NOT NULL DEFAULT 1,
    earned_on DATE NOT NULL,
    claimed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_account_attendance_gifts_user_unclaimed
    ON account_attendance_gifts (user_id, id)
    WHERE claimed_at IS NULL;
