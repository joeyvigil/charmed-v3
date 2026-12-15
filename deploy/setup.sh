#!/bin/bash
# Sets up a new Charmed server. Vultr runs it once, as root, at first boot (it's passed as "user data"); the log is in
# /var/log/charmed-setup.log. @ADMIN_KEY@ and @DEPLOY_KEY@ are replaced with public SSH keys first.
#
# - SSH listens on port 2222 only (port 22 is blocked on the owner's network), keys only, no root login.
# - "admin" can use sudo. "deploy" can only deploy: its key runs charmed-deploy and nothing else.
# - The firewall allows SSH, HTTP and HTTPS. Postgres and the app aren't reachable from outside.
# - The database is copied to /srv/charmed/backups every night, keeping 14 days.
set -euxo pipefail
exec > >(tee -a /var/log/charmed-setup.log) 2>&1
export DEBIAN_FRONTEND=noninteractive

# 1 GB of memory is tight for Postgres, the app and Caddy together; swap absorbs a spike instead of a crash.
if [ ! -f /swapfile ]; then
  fallocate -l 1G /swapfile
  chmod 600 /swapfile
  mkswap /swapfile
  swapon /swapfile
  echo '/swapfile none swap sw 0 0' >> /etc/fstab
fi
echo 'vm.swappiness = 10' > /etc/sysctl.d/90-charmed.conf
sysctl --system

apt-get update
apt-get -y upgrade
apt-get install -y ca-certificates curl ufw unattended-upgrades

# Docker, from Docker's own packages.
install -m 0755 -d /etc/apt/keyrings
curl -fsSL https://download.docker.com/linux/debian/gpg -o /etc/apt/keyrings/docker.asc
echo "deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/docker.asc] https://download.docker.com/linux/debian $(. /etc/os-release && echo "$VERSION_CODENAME") stable" \
  > /etc/apt/sources.list.d/docker.list
apt-get update
apt-get install -y docker-ce docker-ce-cli containerd.io docker-compose-plugin
# Without a limit, container logs grow until the disk is full.
cat > /etc/docker/daemon.json <<'EOF'
{ "log-driver": "json-file", "log-opts": { "max-size": "10m", "max-file": "5" } }
EOF
systemctl restart docker

# Security updates install themselves.
cat > /etc/apt/apt.conf.d/20auto-upgrades <<'EOF'
APT::Periodic::Update-Package-Lists "1";
APT::Periodic::Unattended-Upgrade "1";
EOF
# Some, like the kernel's, need a restart. It takes about a minute, after the night's database copy.
cat > /etc/apt/apt.conf.d/52charmed-restart <<'EOF'
Unattended-Upgrade::Automatic-Reboot "true";
Unattended-Upgrade::Automatic-Reboot-Time "09:30";
EOF

# People.
id admin || useradd --create-home --shell /bin/bash --groups sudo,docker admin
echo 'admin ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/admin
chmod 440 /etc/sudoers.d/admin
install -d -m 700 -o admin -g admin /home/admin/.ssh
echo '@ADMIN_KEY@' > /home/admin/.ssh/authorized_keys
id deploy || useradd --create-home --shell /bin/bash --groups docker deploy
install -d -m 700 -o deploy -g deploy /home/deploy/.ssh
# admin can look in /srv/charmed and run docker compose there.
usermod -aG deploy admin
echo 'command="/usr/local/bin/charmed-deploy",restrict @DEPLOY_KEY@' > /home/deploy/.ssh/authorized_keys
chown admin:admin /home/admin/.ssh/authorized_keys
chown deploy:deploy /home/deploy/.ssh/authorized_keys
chmod 600 /home/admin/.ssh/authorized_keys /home/deploy/.ssh/authorized_keys

# The site's folder. Photos belong to the app's user inside its container ("nobody").
install -d -m 750 -o deploy -g deploy /srv/charmed
install -d -m 750 -o 65534 -g 65534 /srv/charmed/photos /srv/charmed/demo-photos
install -d -m 750 -o root -g root /srv/charmed/backups
if [ ! -f /srv/charmed/.env ]; then
  umask 077
  echo "POSTGRES_PASSWORD=$(openssl rand -hex 24)" > /srv/charmed/.env
  echo "DEMO_POSTGRES_PASSWORD=$(openssl rand -hex 24)" >> /srv/charmed/.env
  echo "RESEND_API_KEY=" >> /srv/charmed/.env
  chown deploy:deploy /srv/charmed/.env
  chmod 640 /srv/charmed/.env
fi

# Deploying: GitHub Actions sends a tar of the app's image, compose.yml and Caddyfile to the deploy user over SSH.
cat > /usr/local/bin/charmed-deploy <<'EOF'
#!/bin/bash
# Run by the deploy user's SSH key, with a tar on stdin: image.tar.gz, compose.yml and Caddyfile.
set -euo pipefail
cd /srv/charmed
incoming=$(mktemp -d)
trap 'rm -rf "$incoming"' EXIT
tar -x -C "$incoming"
# Keep the running image, to go back to by hand: docker tag charmed-app:previous charmed-app:latest
docker image inspect charmed-app:latest >/dev/null 2>&1 && docker tag charmed-app:latest charmed-app:previous
gunzip -c "$incoming/image.tar.gz" | docker load
cmp -s "$incoming/Caddyfile" Caddyfile && caddy_changed=no || caddy_changed=yes
install -m 640 "$incoming/compose.yml" "$incoming/Caddyfile" .
grep -q '^RESEND_API_KEY=.' .env || { echo "RESEND_API_KEY is empty in /srv/charmed/.env"; exit 1; }
docker compose up -d --remove-orphans
# Caddy reads its file only when its container is made.
[ "$caddy_changed" = no ] || docker compose up -d --no-deps --force-recreate caddy
# Migrations run as the app starts; wait for it to answer.
for i in $(seq 90); do
  if docker compose exec -T caddy wget -qO- http://app:8100/api/health >/dev/null 2>&1; then
    echo "deployed: the app is answering"
    docker image prune -f >/dev/null
    exit 0
  fi
  sleep 2
done
echo "the app didn't answer within 3 minutes"
docker compose ps
docker compose logs --tail 50 app
exit 1
EOF
chmod 755 /usr/local/bin/charmed-deploy

# A copy of the database every night. Vultr's backups of the whole server include these.
cat > /usr/local/bin/charmed-backup <<'EOF'
#!/bin/bash
set -euo pipefail
cd /srv/charmed
file=backups/charmed-$(date -u +%F).dump
docker compose exec -T db pg_dump -U charmed -Fc charmed > "$file.part"
mv "$file.part" "$file"
find backups -name 'charmed-*.dump' -mtime +14 -delete
EOF
chmod 755 /usr/local/bin/charmed-backup
cat > /etc/systemd/system/charmed-backup.service <<'EOF'
[Unit]
Description=Copy the Charmed database
[Service]
Type=oneshot
ExecStart=/usr/local/bin/charmed-backup
EOF
cat > /etc/systemd/system/charmed-backup.timer <<'EOF'
[Unit]
Description=Copy the Charmed database every night
[Timer]
OnCalendar=*-*-* 09:00:00 UTC
Persistent=true
[Install]
WantedBy=timers.target
EOF

# Fixes for Postgres 19 and Caddy 2, which Debian's updates don't cover. Sundays, after the database copy.
cat > /usr/local/bin/charmed-update <<'EOF'
#!/bin/bash
set -euo pipefail
cd /srv/charmed
docker compose pull -q db caddy
docker compose up -d
docker image prune -f >/dev/null
EOF
chmod 755 /usr/local/bin/charmed-update
cat > /etc/systemd/system/charmed-update.service <<'EOF'
[Unit]
Description=Update Postgres and Caddy
After=charmed-backup.service
[Service]
Type=oneshot
ExecStart=/usr/local/bin/charmed-update
EOF
cat > /etc/systemd/system/charmed-update.timer <<'EOF'
[Unit]
Description=Update Postgres and Caddy every week
[Timer]
OnCalendar=Sun *-*-* 09:15:00 UTC
Persistent=true
[Install]
WantedBy=timers.target
EOF
systemctl daemon-reload
systemctl enable --now charmed-backup.timer charmed-update.timer

# Firewall. Docker opens the ports it publishes (only Caddy's 80 and 443) by itself.
ufw default deny incoming
ufw default allow outgoing
ufw delete allow 22/tcp 2>/dev/null || true
ufw delete allow 22 2>/dev/null || true
ufw allow 2222/tcp
ufw allow 80/tcp
ufw allow 443/tcp
ufw allow 443/udp
ufw --force enable

# SSH last, so a mistake above leaves the server reachable through Vultr's console.
cat > /etc/ssh/sshd_config.d/10-charmed.conf <<'EOF'
Port 2222
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
EOF
sshd -t
# The port is read by the service; some images start SSH from a socket on port 22 instead.
systemctl disable --now ssh.socket 2>/dev/null || true
systemctl enable ssh
systemctl restart ssh

echo "charmed setup finished"
