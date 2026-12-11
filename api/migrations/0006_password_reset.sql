-- Links from "Forgot your password?". Only the hash is kept, as for sessions.
create table reset_tokens (
    token_hash bytea primary key,
    user_id uuid not null references users on delete cascade,
    expires_at timestamptz not null
);
create index on reset_tokens (user_id);
