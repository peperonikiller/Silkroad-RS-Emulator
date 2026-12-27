-- Both Silk variants share the same permanent limits.
ALTER TABLE characters ADD COLUMN mall_bag_expanded boolean NOT NULL DEFAULT false;
ALTER TABLE account_chest ADD COLUMN mall_expansions smallint NOT NULL DEFAULT 0
    CHECK (mall_expansions BETWEEN 0 AND 2);
