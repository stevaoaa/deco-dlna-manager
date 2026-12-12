FROM ubuntu:24.04
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq samba >/dev/null && rm -rf /var/lib/apt/lists/*
RUN printf '[global]\n  map to guest = Bad User\n  guest account = nobody\n  server min protocol = SMB2\n  server role = standalone server\n  log level = 1\n[HD]\n  path = /share\n  guest ok = yes\n  read only = no\n  force user = root\n  browseable = yes\n' > /etc/samba/smb.conf
CMD ["smbd", "--foreground", "--no-process-group", "--debug-stdout"]
