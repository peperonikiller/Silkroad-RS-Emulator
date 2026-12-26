-- Worn avatar clothes use the slots 13 (hat), 14 (dress), 15 (attachment) and
-- 253 (other clothes). The Devil's Spirit stays in 16 and the bag starts at 17.
-- No row moves, so existing spirits and older backups stay valid.
-- A swap parks one row in -1 inside its transaction.
ALTER TABLE character_items
    ADD CONSTRAINT character_items_slot_range CHECK (slot BETWEEN -1 AND 253);

COMMENT ON COLUMN character_items.slot IS
    '0-12 equipment, 13-15 avatar hat, dress and attachment, 16 spirit, 17-252 bag, 253 other avatar clothes';
