-- Only ITEM_TRADE_SPECIAL_BOX is stored here. Keep the boxes if a career is reset.
ALTER TABLE characters ADD COLUMN specialty_boxes smallint NOT NULL DEFAULT 0
    CHECK (specialty_boxes BETWEEN 0 AND 120);
