create table users (
    id uuid primary key default gen_random_uuid(),
    email text not null unique check (email = lower(email)),
    password_hash text not null,
    email_verified_at timestamptz,
    created_at timestamptz not null default now()
);

-- What other members can see. The birthdate is the exception: only the age ever leaves the API.
create table profiles (
    user_id uuid primary key references users on delete cascade,
    name text not null check (length(name) between 1 and 40),
    birthdate date not null,
    gender text check (gender in ('Woman', 'Man', 'Nonbinary')),
    interested_in text[] not null default '{}',
    looking_for text[] not null default '{}',
    city text not null default '',
    bio text not null default '' check (length(bio) <= 1000),
    platforms text[] not null default '{}',
    hobbies text[] not null default '{}',
    pets text,
    kids text,
    drinking text,
    theme text not null default 'Charmed',
    updated_at timestamptz not null default now()
);

-- Favorites on the profile shelf: up to 5 games and 3 of everything else.
create table shelf_items (
    user_id uuid not null references profiles on delete cascade,
    kind text not null check (kind in ('games', 'movies', 'shows', 'books')),
    position smallint not null,
    title text not null check (length(title) between 1 and 26),
    primary key (user_id, kind, position),
    check (position between 1 and case kind when 'games' then 5 else 3 end)
);

-- Tokens are random, so a plain SHA-256 is enough. Only the hash is stored: a leaked backup can't be used to log in.
create table sessions (
    token_hash bytea primary key,
    user_id uuid not null references users on delete cascade,
    created_at timestamptz not null default now(),
    expires_at timestamptz not null
);
create index on sessions (user_id);
create index on sessions (expires_at);

create table email_tokens (
    token_hash bytea primary key,
    user_id uuid not null references users on delete cascade,
    expires_at timestamptz not null
);
create index on email_tokens (user_id);
