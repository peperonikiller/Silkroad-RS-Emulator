-- Apply as the game DB owner after discord.sql and the consignment migration.
-- The portal never gets access to edit listings. Unlinking clears all subscriptions.
CREATE TABLE IF NOT EXISTS road_sale_subscriber (
    server_id integer NOT NULL,
    discord_id text NOT NULL REFERENCES road_discord(discord_id) ON DELETE CASCADE,
    PRIMARY KEY(server_id, discord_id)
);
CREATE TABLE IF NOT EXISTS road_sale_notice (
    server_id integer NOT NULL, listing integer NOT NULL, discord_id text NOT NULL,
    created timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(server_id, listing),
    FOREIGN KEY(server_id,discord_id) REFERENCES road_sale_subscriber ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS road_recruitment (
    server_id integer NOT NULL, discord_id text NOT NULL REFERENCES road_discord(discord_id) ON DELETE CASCADE,
    guild_id integer NOT NULL REFERENCES local_guild(id) ON DELETE CASCADE,
    created timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(server_id,discord_id)
);
GRANT SELECT,INSERT,DELETE ON road_sale_subscriber,road_recruitment TO rusty_website;
GRANT UPDATE(guild_id,created) ON road_recruitment TO rusty_website;
GRANT SELECT,DELETE ON road_sale_notice TO rusty_website;

-- Record only the transition. Rolling back the purchase also rolls back the notice.
CREATE OR REPLACE FUNCTION public.road_queue_sale() RETURNS trigger LANGUAGE plpgsql
SET search_path = pg_catalog AS $$
BEGIN
    INSERT INTO public.road_sale_notice(server_id,listing,discord_id)
      SELECT NEW.server_id,NEW.id,d.discord_id
      FROM public.characters c JOIN public.road_discord d ON c.user_id=d.user_id
      JOIN public.road_sale_subscriber s ON s.discord_id=d.discord_id AND s.server_id=c.server_id
      WHERE c.id=NEW.seller_id AND c.server_id=NEW.server_id
      ON CONFLICT DO NOTHING;
    RETURN NEW;
EXCEPTION WHEN OTHERS THEN
    -- The optional portal must not prevent sales, including during an unlink.
    RAISE WARNING 'Could not queue consignment notification (%)', SQLSTATE;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS road_sale ON consignment_listings;
CREATE TRIGGER road_sale AFTER UPDATE OF sold ON consignment_listings
FOR EACH ROW WHEN (NEW.sold AND NOT OLD.sold) EXECUTE FUNCTION public.road_queue_sale();
