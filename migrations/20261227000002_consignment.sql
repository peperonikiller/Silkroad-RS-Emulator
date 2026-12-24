-- Goods on the consignment market. A listing leaves the bag when it is
-- registered and stays here until the seller collects the item or the gold.
-- Times are seconds since 1970, as the client reads them.
CREATE TABLE consignment_listings (
    id SERIAL PRIMARY KEY,
    server_id INTEGER NOT NULL,
    seller_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    -- The buyer owns the item once a listing is sold. The row then only
    -- stands for the seller's gold.
    sold BOOLEAN NOT NULL DEFAULT FALSE,
    ends_at BIGINT NOT NULL,
    category INTEGER NOT NULL,
    -- 0 when the item has no degree.
    degree SMALLINT NOT NULL,
    price BIGINT NOT NULL CHECK (price > 0),
    deposit BIGINT NOT NULL CHECK (deposit >= 0),
    fee BIGINT NOT NULL CHECK (fee >= 0 AND fee <= price),
    item_obj_id INTEGER NOT NULL,
    upgrade_level SMALLINT NOT NULL,
    variance BIGINT,
    amount SMALLINT NOT NULL CHECK (amount > 0),
    durability INTEGER,
    magic BIGINT[] NOT NULL,
    advanced SMALLINT NOT NULL,
    sockets BIGINT[] NOT NULL
);

CREATE INDEX consignment_listings_seller ON consignment_listings (seller_id);
CREATE INDEX consignment_listings_category ON consignment_listings (server_id, category, price) WHERE NOT sold;
CREATE INDEX consignment_listings_item ON consignment_listings (server_id, item_obj_id, price) WHERE NOT sold;
