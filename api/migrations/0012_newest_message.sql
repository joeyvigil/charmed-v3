-- The newest message in each conversation. Someone has something unread exactly when it's past what they've seen,
-- since sending marks your own message as seen. The conversation list, the unread number and the email alerts used to
-- search the messages table for that, which at 5.9 million messages meant reading from disk.
alter table conversations add last_id bigint not null default 0;
update conversations c set last_id = coalesce((select max(id) from messages where conversation = c.id), 0);
