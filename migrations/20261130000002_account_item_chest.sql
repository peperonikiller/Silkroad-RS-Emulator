CREATE TABLE IF NOT EXISTS account_item_chest (
    id BIGSERIAL PRIMARY KEY,
    user_id INT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    item_ref_id INT NOT NULL,
    item_code VARCHAR NOT NULL,
    amount INT NOT NULL DEFAULT 1,
    upgrade_level SMALLINT NOT NULL DEFAULT 0,
    variance BIGINT,
    source_type INT NOT NULL DEFAULT 3,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    claimed_at TIMESTAMPTZ,
    claimed_by_character VARCHAR
);

CREATE INDEX IF NOT EXISTS idx_account_item_chest_unclaimed
    ON account_item_chest (user_id, id)
    WHERE claimed_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_account_item_chest_history
    ON account_item_chest (user_id, claimed_at DESC, id DESC)
    WHERE claimed_at IS NOT NULL;
