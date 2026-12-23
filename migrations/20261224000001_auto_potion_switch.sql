-- The native master switch is independent of the per-item checkboxes.
ALTER TABLE character_macro_settings
    ADD COLUMN potion_enabled boolean NOT NULL DEFAULT false,
    ADD CONSTRAINT potion_section_only CHECK (section = 0 OR NOT potion_enabled);
