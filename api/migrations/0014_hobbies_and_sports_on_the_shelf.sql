-- Hobbies move onto the shelf, next to a new kind, sports: {"hobbies": [...], "sports": [...]} in profiles.shelf.
-- The hobbies column stays for now, so the previous version can still run. Nothing reads it anymore.
update profiles set shelf = shelf || jsonb_build_object('hobbies', to_jsonb(hobbies[1:5])) where hobbies <> '{}';

-- Search's words, now from the name, city and shelf.
create or replace function profile_words(member uuid) returns text language sql stable
return (select unaccent(lower(concat_ws(' ', p.name, p.city,
                                        (select string_agg(title, ' ')
                                         from jsonb_each(p.shelf) kind, jsonb_array_elements_text(kind.value) title))))
        from profiles p where p.user_id = member);
-- What the "Plays" filter looks in: games and sports.
create or replace function profile_games(member uuid) returns text[] language sql stable
return (select array(select lower(title)
                     from unnest(array['games', 'sports']) kind, jsonb_array_elements_text(p.shelf -> kind) title)
        from profiles p where p.user_id = member);
update profiles set words = profile_words(user_id), games = profile_games(user_id);
