-- One conversation per pair of people, whoever wrote first. a is the smaller id.
create table conversations (
    id uuid primary key default gen_random_uuid(),
    a uuid not null references profiles on delete cascade,
    b uuid not null references profiles on delete cascade,
    started_by uuid not null,
    created_at timestamptz not null default now(),
    last_at timestamptz not null default now(),
    -- Until the other person replies, the conversation is in their Requests.
    replied_at timestamptz,
    -- They declined the request: it's gone for them, and over for whoever started it.
    declined_at timestamptz,
    -- The newest message each of them has seen.
    a_read bigint not null default 0,
    b_read bigint not null default 0,
    unique (a, b),
    check (a < b),
    check (started_by in (a, b))
);
create index on conversations (b);
create index on conversations (started_by, created_at);

create table messages (
    id bigint generated always as identity primary key,
    conversation uuid not null references conversations on delete cascade,
    sender uuid not null,
    body text not null check (length(body) between 1 and 2000),
    -- "Asking about this photo": one of the other person's photos.
    photo uuid references photos on delete set null,
    created_at timestamptz not null default now()
);
create index on messages (conversation, id);

-- Either side of a block hides both people from each other everywhere.
create table blocks (
    blocker uuid not null references profiles on delete cascade,
    blocked uuid not null references profiles on delete cascade,
    created_at timestamptz not null default now(),
    primary key (blocker, blocked)
);
create index on blocks (blocked);

create table reports (
    id bigint generated always as identity primary key,
    reporter uuid references profiles on delete set null,
    reported uuid not null references profiles on delete cascade,
    reason text not null check (reason in ('Fake profile', 'Unwanted messages', 'Offensive photo or text', 'Seems under 18', 'Something else')),
    note text not null default '' check (length(note) <= 1000),
    created_at timestamptz not null default now(),
    closed_at timestamptz
);
create index on reports (created_at) where closed_at is null;
