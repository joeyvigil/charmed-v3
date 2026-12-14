-- The shelf moves into the profile row, as {"games": [...], "movies": [...], "shows": [...], "books": [...]}. As its own
-- table it was 14 rows a member, read on every profile shown: at 100,000 members, 163 MB that had to stay in memory
-- next to the profiles.
alter table profiles add shelf jsonb not null default '{}';
update profiles p set shelf = coalesce(
    (select jsonb_object_agg(kind, titles)
     from (select kind, jsonb_agg(title order by position) as titles from shelf_items where user_id = p.user_id group by kind) s),
    '{}');

-- Search's words and games, now from the profile row alone.
create or replace function profile_words(member uuid) returns text language sql stable
return (select unaccent(lower(concat_ws(' ', p.name, p.city, array_to_string(p.hobbies, ' '),
                                        (select string_agg(title, ' ')
                                         from jsonb_each(p.shelf) kind, jsonb_array_elements_text(kind.value) title))))
        from profiles p where p.user_id = member);
create or replace function profile_games(member uuid) returns text[] language sql stable
return (select array(select lower(title) from jsonb_array_elements_text(p.shelf -> 'games') title)
        from profiles p where p.user_id = member);

drop table shelf_items;
