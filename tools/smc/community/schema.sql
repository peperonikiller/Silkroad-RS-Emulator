-- Optional portal. The one game password verifier stays in users.
-- Match the shard bootstrap even if the portal is provisioned before its first start.
ALTER TABLE public.news ADD COLUMN IF NOT EXISTS category VARCHAR(32) NOT NULL DEFAULT 'Notice';
CREATE TABLE IF NOT EXISTS road_accounts (
    user_id integer PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    email text UNIQUE NOT NULL CHECK(email=lower(email)),
    verified boolean NOT NULL DEFAULT false,
    is_admin boolean NOT NULL DEFAULT false,
    joined timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE road_accounts ADD COLUMN IF NOT EXISTS handle text NOT NULL DEFAULT gen_random_uuid()::text;
CREATE TABLE IF NOT EXISTS road_profiles (
    character_id integer PRIMARY KEY REFERENCES characters(id) ON DELETE CASCADE,
    user_id integer NOT NULL REFERENCES road_accounts(user_id) ON DELETE CASCADE,
    listed boolean NOT NULL DEFAULT true,
    featured boolean NOT NULL DEFAULT false,
    motto text NOT NULL DEFAULT '' CHECK(length(motto)<=100)
);
CREATE UNIQUE INDEX IF NOT EXISTS road_one_featured ON road_profiles(user_id) WHERE featured;
CREATE TABLE IF NOT EXISTS road_topics (
    id serial PRIMARY KEY, board text NOT NULL CHECK(board IN ('general','parties','trading','help','bugs')),
    user_id integer REFERENCES road_accounts(user_id) ON DELETE SET NULL,
    title text NOT NULL CHECK(length(title) BETWEEN 3 AND 96),
    body text NOT NULL CHECK(length(body) BETWEEN 1 AND 4000),
    created timestamptz NOT NULL DEFAULT now(), bumped timestamptz NOT NULL DEFAULT now(),
    locked boolean NOT NULL DEFAULT false, hidden boolean NOT NULL DEFAULT false
);
CREATE INDEX IF NOT EXISTS road_topic_order ON road_topics(bumped DESC);
CREATE TABLE IF NOT EXISTS road_replies (
    id serial PRIMARY KEY, topic_id integer NOT NULL REFERENCES road_topics(id) ON DELETE CASCADE,
    user_id integer REFERENCES road_accounts(user_id) ON DELETE SET NULL,
    body text NOT NULL CHECK(length(body) BETWEEN 1 AND 4000),
    created timestamptz NOT NULL DEFAULT now(), hidden boolean NOT NULL DEFAULT false
);
CREATE INDEX IF NOT EXISTS road_topic_posts ON road_replies(topic_id,id);
CREATE TABLE IF NOT EXISTS road_mail (
    user_id integer REFERENCES road_accounts(user_id) ON DELETE CASCADE,
    action text CHECK(action IN ('verify','reset')), digest text NOT NULL UNIQUE,
    expires timestamptz NOT NULL, PRIMARY KEY(user_id,action)
);

-- News and staff discussions share the moderated reply stream.
ALTER TABLE road_topics DROP CONSTRAINT IF EXISTS road_topics_board_check;
ALTER TABLE road_topics ADD CONSTRAINT road_topics_board_check CHECK(board IN ('general','parties','trading','help','bugs','news','staff'));
ALTER TABLE road_topics ADD COLUMN IF NOT EXISTS pinned boolean NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS staff_character integer REFERENCES characters(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS road_post_history ON road_replies(user_id,created DESC);
CREATE INDEX IF NOT EXISTS road_news ON road_topics(board,created DESC) WHERE NOT hidden;

-- Launcher art is already cropped to 400 x 300 and re-encoded as PNG by the portal.
CREATE TABLE IF NOT EXISTS road_launcher_art (
    id integer PRIMARY KEY REFERENCES news(id) ON DELETE CASCADE,
    png bytea NOT NULL CHECK(octet_length(png) BETWEEN 64 AND 600000)
);
CREATE INDEX IF NOT EXISTS road_gm_by_account ON characters(user_id,server_id) WHERE gm AND deletion_end IS NULL;
