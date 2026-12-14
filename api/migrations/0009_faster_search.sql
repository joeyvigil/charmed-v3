-- Search finds the nearest people through an index, instead of measuring the distance to everyone and sorting.
-- A place is a point on a sphere of radius 1: the straight line between two of them grows with the distance over the
-- surface, so ordering by it is ordering by miles. cube is part of Postgres (contrib); its GiST index walks points
-- nearest first.
create extension if not exists cube;

-- When they joined, kept with the profile so search can sort by it without looking up each account.
alter table profiles add joined timestamptz not null default now();
update profiles p set joined = u.created_at from users u where u.id = p.user_id;

-- The functions are written as standard SQL bodies, which Postgres resolves now rather than when called: restoring a
-- backup calls them with no schemas to look in, which is how earthdistance's indexes break restores. Strict: without
-- a place (a profile without a city yet) there is no point.

-- A place, for the one searching.
create function place_point(lat double precision, lon double precision) returns cube
language sql immutable strict parallel safe
return cube(array[cos(radians(lat)) * cos(radians(lon)), cos(radians(lat)) * sin(radians(lon)), sin(radians(lat)), 0]);

-- A member's place, moved a hair in a fourth direction, further the earlier they joined: at most 1e-7, which is
-- 0.6 metres on this scale. Everyone in a city shares one place, and search shows the newest of them first. This way
-- the newest is also the nearest, so the index can stop after a page instead of reading the whole city: New York
-- once had 7,000 members at one point. The hair is far too small to move anyone past another place.
create function member_point(lat double precision, lon double precision, joined timestamptz) returns cube
language sql immutable strict parallel safe
return cube(array[cos(radians(lat)) * cos(radians(lon)), cos(radians(lat)) * sin(radians(lon)), sin(radians(lat)),
                  1.7e-17 * extract(epoch from ('2200-01-01 00:00Z'::timestamptz - joined))]);

alter table profiles add place cube generated always as (member_point(lat, lon, joined)) stored;
create index profiles_place on profiles using gist (place);

-- What a search's words are looked for in, lowercase and without accents, and the games on their shelf, lowercase.
-- Both are kept up to date when a profile is saved. Working them out for every profile on every search was most of
-- the work of a search with words or games.
create function profile_words(member uuid) returns text language sql stable
return (select unaccent(lower(concat_ws(' ', p.name, p.city, array_to_string(p.hobbies, ' '),
                                        (select string_agg(title, ' ' order by kind, position)
                                         from shelf_items where user_id = p.user_id))))
        from profiles p where p.user_id = member);
create function profile_games(member uuid) returns text[] language sql stable
return array(select lower(title) from shelf_items where user_id = member and kind = 'games' order by position);

alter table profiles add words text not null default '', add games text[] not null default '{}';
update profiles set words = profile_words(user_id), games = profile_games(user_id);

-- Finds the profiles holding a word without reading the others. pg_trgm is part of Postgres (contrib).
create extension if not exists pg_trgm;
create index profiles_words on profiles using gin (words gin_trgm_ops);
