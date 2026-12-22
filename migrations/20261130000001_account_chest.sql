CREATE TABLE IF NOT EXISTS account_chest (
    user_id INT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    capacity SMALLINT NOT NULL DEFAULT 150 CHECK (capacity > 0 AND capacity <= 240),
    gold BIGINT NOT NULL DEFAULT 0 CHECK (gold >= 0)
);

CREATE TABLE IF NOT EXISTS account_chest_items (
    id SERIAL PRIMARY KEY,
    user_id INT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    slot SMALLINT NOT NULL CHECK (slot >= 0),
    item_obj_id INT NOT NULL,
    upgrade_level SMALLINT NOT NULL DEFAULT 0,
    variance BIGINT,
    amount SMALLINT NOT NULL DEFAULT 1 CHECK (amount > 0),
    CONSTRAINT account_chest_items_user_slot_uniq UNIQUE (user_id, slot)
);

CREATE INDEX IF NOT EXISTS idx_account_chest_items_user_id
    ON account_chest_items (user_id);
