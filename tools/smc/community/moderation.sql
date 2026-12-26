-- Run as the owner after schema.sql. Hidden rows pre-dating this migration
-- stay in the archive indefinitely. Only explicit trash actions start a timer.
ALTER TABLE road_topics
    ADD COLUMN IF NOT EXISTS archived_at timestamptz,
    ADD COLUMN IF NOT EXISTS trashed_at timestamptz,
    ADD COLUMN IF NOT EXISTS edited_at timestamptz,
    ADD COLUMN IF NOT EXISTS revision integer NOT NULL DEFAULT 0;
ALTER TABLE road_replies
    ADD COLUMN IF NOT EXISTS archived_at timestamptz,
    ADD COLUMN IF NOT EXISTS trashed_at timestamptz,
    ADD COLUMN IF NOT EXISTS edited_at timestamptz,
    ADD COLUMN IF NOT EXISTS revision integer NOT NULL DEFAULT 0;
UPDATE road_topics SET archived_at=now() WHERE hidden AND archived_at IS NULL AND trashed_at IS NULL;
UPDATE road_replies SET archived_at=now() WHERE hidden AND archived_at IS NULL AND trashed_at IS NULL;
CREATE INDEX IF NOT EXISTS road_topic_expiry ON road_topics(trashed_at) WHERE trashed_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS road_reply_expiry ON road_replies(trashed_at) WHERE trashed_at IS NOT NULL;

-- No arbitrary DELETE grant, arguments or caller-supplied cutoff. A trashed
-- discussion owns all of its replies through the existing ON DELETE CASCADE.
CREATE OR REPLACE FUNCTION public.road_empty_expired_trash() RETURNS void
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog AS $$
    DELETE FROM public.road_topics WHERE trashed_at <= statement_timestamp() - interval '72 hours';
    DELETE FROM public.road_replies WHERE trashed_at <= statement_timestamp() - interval '72 hours';
$$;
REVOKE ALL ON FUNCTION public.road_empty_expired_trash() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION public.road_empty_expired_trash() TO rusty_website;
GRANT UPDATE(title,body,edited_at,pinned,archived_at,trashed_at,revision) ON road_topics TO rusty_website;
GRANT UPDATE(body,edited_at,archived_at,trashed_at,revision) ON road_replies TO rusty_website;
