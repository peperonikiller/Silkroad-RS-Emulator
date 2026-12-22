CREATE TABLE account_attendance (
    user_id integer NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    attended_on date NOT NULL,
    PRIMARY KEY (user_id, attended_on)
);
