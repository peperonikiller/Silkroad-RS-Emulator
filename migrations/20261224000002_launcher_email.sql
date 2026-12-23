-- Existing accounts and operator-created users do not require an address.
ALTER TABLE users ADD COLUMN email varchar(254);
