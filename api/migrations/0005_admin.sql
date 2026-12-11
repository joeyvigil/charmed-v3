-- Admins are made by hand in the database: see README.md.
alter table users
    add is_admin boolean not null default false,
    -- A suspended member can't log in, and nobody sees them anywhere.
    add suspended_at timestamptz,
    add suspended_reason text not null default '';

alter table reports
    add closed_by uuid references users on delete set null,
    add outcome text not null default '';
