create table photos (
    id uuid primary key,
    user_id uuid not null references profiles on delete cascade,
    position smallint not null,
    created_at timestamptz not null default now()
);
create index on photos (user_id, position);

-- Files can't be deleted in a transaction. Whenever a photo row goes, even because its account went, the id lands
-- here, and the app removes the files and then this row. If that fails it tries again later.
create table photo_trash (
    id uuid primary key,
    deleted_at timestamptz not null default now()
);

create function trash_photo() returns trigger language plpgsql as $$
begin
    insert into photo_trash (id) values (old.id);
    return old;
end $$;

create trigger trash_photo after delete on photos for each row execute function trash_photo();
