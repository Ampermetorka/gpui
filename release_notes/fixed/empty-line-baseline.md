gpui: Give an empty line of text the ascent and descent of its font, as other
lines have. In a row with `items_baseline`, an empty text used to sit too low and
make the row taller until it got its first character.
