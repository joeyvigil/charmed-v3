-- Message alerts look at conversations active in the last three days, every minute. Without this they read them all.
create index conversations_last_at on conversations (last_at);
