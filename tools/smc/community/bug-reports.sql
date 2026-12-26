-- Run with psql -1 -v ON_ERROR_STOP=1 after the community schema.
ALTER TABLE road_topics DROP CONSTRAINT IF EXISTS road_topics_board_check;
ALTER TABLE road_topics ADD CONSTRAINT road_topics_board_check CHECK(board IN ('general','parties','trading','help','bugs','news','staff'));
