ALTER TABLE farm_plots ADD COLUMN boundary jsonb CHECK (boundary IS NULL OR (jsonb_typeof(boundary) = 'array' AND jsonb_array_length(boundary) BETWEEN 3 AND 500));
