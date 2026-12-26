-- A target run seals the existing Trader Sack. A consignment transfers
-- the contents out of the sack until the character collects the proceeds.
ALTER TABLE characters
    ADD COLUMN job_target_trade boolean NOT NULL DEFAULT false,
    ADD COLUMN job_consign_count smallint NOT NULL DEFAULT 0,
    ADD COLUMN job_consign_due bigint NOT NULL DEFAULT 0,
    ADD CONSTRAINT job_run_balance CHECK (
        job_consign_count BETWEEN 0 AND 120 AND
        ((job_consign_count = 0 AND job_consign_due = 0) OR
         (job_consign_count > 0 AND job_consign_due > 0)) AND
        (NOT job_target_trade OR (specialty_boxes > 0 AND job_consign_count = 0))
    );
