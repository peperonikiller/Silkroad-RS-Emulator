-- Recipes a character has learned. The ids are those of refalchemy_mk_recipedata.
CREATE TABLE character_recipes (
    character_id integer NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
    recipe_id integer NOT NULL CHECK (recipe_id > 0),
    learned_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (character_id, recipe_id)
);
