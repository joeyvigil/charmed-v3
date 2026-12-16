-- Hobbies move onto the shelf, next to a new kind, sports: {"hobbies": [...], "sports": [...]} in profiles.shelf.
-- The hobbies and games columns stay for now, so the previous version can still run. Nothing reads them anymore:
-- search looks on the shelf itself.
update profiles set shelf = shelf || jsonb_build_object('hobbies', to_jsonb(hobbies[1:5])) where hobbies <> '{}';

-- Search's words, now from the name, city and shelf.
create or replace function profile_words(member uuid) returns text language sql stable
return (select unaccent(lower(concat_ws(' ', p.name, p.city,
                                        (select string_agg(title, ' ')
                                         from jsonb_each(p.shelf) kind, jsonb_array_elements_text(kind.value) title))))
        from profiles p where p.user_id = member);
update profiles set words = profile_words(user_id);
