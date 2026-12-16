-- Fills the load test database with made-up members. Only for the charmed_bench database: see bench/README.md.
-- Expects a table `places (i, name, lat, lon)` loaded just before from api/src/places.tsv, biggest places first.
-- psql variables: members (how many), sessions (how many of them are logged in for the load test).
\set ON_ERROR_STOP on
\timing on

do $$ begin
    if current_database() <> 'charmed_bench' then
        raise exception 'seed.sql only fills charmed_bench, not %', current_database();
    end if;
end $$;

truncate users, mail_days cascade;

create temporary table words as select
    '{Ava,Mia,Zoe,Lily,Nora,Ivy,Ruby,Maya,Rosa,Priya,Hana,Leah,Iris,Jade,Elena,Sofia,Tess,Cora,Wren,Luna,Liam,Noah,Eli,
      Leo,Owen,Jack,Theo,Sam,Ezra,Kai,Finn,Omar,Jonah,Luis,Marco,Diego,Ravi,Kenji,Alex,Riley,Jordan,Quinn,Avery,Rowan,
      Sage,Robin,Casey,Jamie,Emery,Skyler}'::text[] as names,
    '{Hi! Your shelf is great.,What are you playing lately?,Haha same,I love that game too. Who do you main?,
      Want to play sometime this week?,That sounds fun,How was your day?,Have you seen the new trailer?,
      I''m free Saturday evening.,Ok! Talk soon,Good morning :),That''s so cool,What got you into it?,
      Honestly the soundtrack alone,Ooh tell me more}'::text[] as bodies;

create temporary table titles (kind text, title text);
insert into titles select 'games', unnest('{Stardew Valley,Hades,Celeste,Minecraft,Elden Ring,Zelda: Tears,
    Animal Crossing,Overwatch 2,Baldur''s Gate 3,Hollow Knight,Portal 2,Mario Kart 8,Fortnite,Valorant,Apex Legends,
    The Sims 4,Final Fantasy XIV,Pokémon Scarlet,Disco Elysium,Outer Wilds,Rocket League,Splatoon 3,Dead Cells,Terraria,
    Monster Hunter Rise,Persona 5,Cyberpunk 2077,Among Us,League of Legends,Dota 2,Destiny 2,Hearthstone,
    Slay the Spire,Dark Souls III,Skyrim,Halo Infinite,Red Dead 2,It Takes Two,Unpacked,Spiritfarer}'::text[]);
insert into titles select 'movies', unnest('{Spirited Away,Inception,Arrival,Paddington 2,Dune,Coco,Parasite,Up,
    Alien,The Matrix,Amélie,Moonlight,Her,Jaws,Heat,Fargo}'::text[]);
insert into titles select 'shows', unnest('{The Last of Us,Arcane,Severance,Fleabag,The Bear,Succession,Bluey,
    Castlevania,Ted Lasso,Dark,Frieren,Andor,Shogun,Abbott Elementary}'::text[]);
insert into titles select 'books', unnest('{Dune,Piranesi,The Hobbit,Circe,Educated,Beloved,Klara and the Sun,Babel,
    Project Hail Mary,The Road,Normal People,Middlemarch,Recursion,Neuromancer}'::text[]);

-- Members. The biggest places are much more likely, as in real life.
create temporary table m as
select n, gen_random_uuid() as id,
       1 + floor((select count(*) from places) * random() ^ 4)::int as place,
       floor(random() * 3)::int as r1, floor(random() * 3)::int as r2, floor(random() * 5)::int as r3,
       now() - random() * interval '365 days' as joined
from generate_series(1, :members) n;
create index on m (n);

insert into users (id, email, password_hash, email_verified_at, created_at)
select id, 'bench' || n || '@bench.invalid', 'none', now(), joined from m;

insert into profiles (user_id, name, birthdate, gender, interested_in, looking_for, city, lat, lon, bio, platforms,
                      pets, kids, drinking, theme, joined)
select m.id,
       w.names[1 + floor(random() * array_length(w.names, 1))::int],
       current_date - (365.25 * (18 + random() * 37))::int,
       (array['Woman', 'Man', 'Nonbinary'])[1 + m.r1],
       (case m.r1 when 0 then '{Man}' when 1 then '{Woman}' else '{Woman,Man,Nonbinary}' end)::text[],
       (case m.r2 when 0 then '{Dating}' when 1 then '{Dating,Someone to play with}'
                  else '{Friends,Someone to play with}' end)::text[],
       pl.name, pl.lat, pl.lon,
       'Mostly cozy games, sometimes a souls game when I want to suffer. Looking for someone to play co-op with.',
       (case m.r3 when 0 then '{PC}' when 1 then '{Switch,PC}' when 2 then '{PlayStation}' when 3 then '{Xbox,PC}'
                  else '{Mobile}' end)::text[],
       'Cat', 'Not sure', 'Sometimes', 'Charmed', m.joined
from m join places pl on pl.i = m.place cross join words w;

update profiles p set shelf = t.shelf || '{"hobbies": ["Cooking", "Hiking"]}'
from m
cross join lateral (
    select jsonb_object_agg(kind, titles) as shelf from (
        select kind, jsonb_agg(title order by r) as titles from (
            select kind, title, row_number() over (partition by kind order by random() + 0 * m.n) as r from titles) x
        where r <= case kind when 'games' then 5 else 3 end
        group by kind) k) t
where p.user_id = m.id;

update profiles set words = profile_words(user_id), games = profile_games(user_id);

insert into photos (id, user_id, position)
select gen_random_uuid(), m.id, i from m, generate_series(1, 1 + floor(random() * 6 + 0 * m.n)::int) i;

-- About ten conversations each; most were replied to.
create temporary table c as
with pairs as materialized (
    select 1 + floor(random() * :members)::int as x, 1 + floor(random() * :members)::int as y
    from generate_series(1, :members * 5))
select distinct on (least(m1.id, m2.id), greatest(m1.id, m2.id))
       least(m1.id, m2.id) as a, greatest(m1.id, m2.id) as b, m1.id as started_by,
       now() - random() * interval '180 days' as created_at,
       random() < 0.7 as replied, random() < 0.05 as declined, 1 + floor(random() * 30)::int as k
from pairs join m m1 on m1.n = pairs.x join m m2 on m2.n = pairs.y
where pairs.x <> pairs.y;

insert into conversations (a, b, started_by, created_at, last_at, replied_at, declined_at)
select a, b, started_by, created_at, created_at,
       case when replied then created_at + interval '5 minutes' end,
       case when not replied and declined then created_at + interval '1 day' end
from c;

-- In time order, so ids grow with time as on the real site. Replies alternate; requests are 1 to 3 messages.
insert into messages (conversation, sender, body, created_at)
select conv.id,
       case when i % 2 = 1 or conv.replied_at is null then conv.started_by
            when conv.started_by = conv.a then conv.b else conv.a end,
       w.bodies[1 + floor(random() * array_length(w.bodies, 1))::int],
       conv.created_at + i * interval '7 minutes'
from conversations conv
join c on c.a = conv.a and c.b = conv.b
cross join words w
cross join lateral generate_series(1, case when conv.replied_at is null then least(c.k, 3) else c.k end) i
order by conv.created_at + i * interval '7 minutes';

-- Most have read everything; about one in five has something new.
update conversations
set last_at = last.at,
    a_read = case when random() < 0.8 then last.id else 0 end,
    b_read = case when random() < 0.8 then last.id else 0 end
from (select conversation, max(id) as id, max(created_at) as at from messages group by conversation) last
where last.conversation = conversations.id;
update conversations set a_alerted = a_read, b_alerted = b_read;

insert into blocks (blocker, blocked)
select m1.id, m2.id from m m1 join m m2 on m2.n = m1.n + 1 where m1.n % 200 = 0;

-- Logged in members for the load generator. The cookie holds the token; the database keeps its SHA-256, as for real.
insert into sessions (token_hash, user_id, expires_at)
select sha256(convert_to('bench-' || n, 'UTF8')), id, now() + interval '30 days' from m where n <= :sessions;

drop table if exists bench_sessions;
create table bench_sessions as
select n, 'bench-' || n as token, m.id as member,
       array(select case when conv.a = m.id then conv.b else conv.a end from conversations conv
             where m.id in (conv.a, conv.b) and conv.replied_at is not null
             order by conv.last_at desc limit 20) as partners
from m where n <= :sessions;

-- Filling rewrites every profile and conversation a few times, which leaves more than half of those tables empty, and
-- then searches wade through the gaps. Real edits reuse the space. "full" packs the tables, the second vacuum marks
-- their pages as settled for index-only scans.
vacuum full analyze;
vacuum;
select (select count(*) from users) as members, (select count(*) from conversations) as conversations,
       (select count(*) from messages) as messages, pg_size_pretty(pg_database_size(current_database())) as size;
