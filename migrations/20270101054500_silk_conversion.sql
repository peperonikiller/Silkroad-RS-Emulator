-- A conversion creates a Premium debit and a matching Normal credit.
ALTER TABLE silk_journal DROP CONSTRAINT silk_journal_reason_check,
    ADD CONSTRAINT silk_journal_reason_check CHECK (
        reason IN ('purchase','grant','hour','rate','supporter_rate','supporter')
        OR (reason='convert' AND actor=account AND
            ((premium AND delta<0 AND request_id IS NOT NULL)
             OR (NOT premium AND delta>0 AND request_id IS NULL)))
    );
