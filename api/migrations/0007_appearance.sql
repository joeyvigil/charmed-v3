-- How the site looks to this member, on every device: 'charmed' (light, as designed), 'dark', or 'device' (follows
-- the device's own light or dark setting). Their profile theme is separate: it's how others see their profile.
alter table users add appearance text not null default 'charmed' check (appearance in ('charmed', 'dark', 'device'));
