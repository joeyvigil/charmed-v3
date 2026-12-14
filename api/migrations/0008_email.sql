-- Emails sent each UTC day. The free Resend plan stops at 100, and account emails come before message alerts.
create table mail_days (
    day date primary key,
    sent int not null
);

-- "Email me when someone writes and I'm away", on the Account page.
alter table users add message_emails boolean not null default true;
-- When we last emailed them about messages, or (admins) about reports. At most one of each an hour.
alter table users add messages_alerted_at timestamptz, add reports_alerted_at timestamptz;
-- The newest message each side has been emailed about. Nothing more about a conversation until they've read up to it.
alter table conversations add a_alerted bigint not null default 0, add b_alerted bigint not null default 0;
