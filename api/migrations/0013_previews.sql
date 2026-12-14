-- What the conversation list shows of the newest message, kept with the conversation: who wrote it and how it starts.
-- Fetching each newest message meant a read from the largest table, often from disk.
alter table conversations add last_sender uuid, add last_preview text not null default '';
update conversations c set last_sender = m.sender, last_preview = left(m.body, 200)
from messages m where m.id = c.last_id;

-- A person's photos in order, from the index alone: every search result, profile and conversation asks for them.
create index photos_in_order on photos (user_id, position, id);
drop index photos_user_id_position_idx;
