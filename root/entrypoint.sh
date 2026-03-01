#!/bin/bash
set -e

# Root server requires config in ~/.sentinel/config.toml
mkdir -p ~/.sentinel

cat <<EOF > ~/.sentinel/config.toml
[root]
ip = "$ROOT_IP"
port = $ROOT_PORT
EOF

echo "Starting Sentinel Root Server on $ROOT_IP:$ROOT_PORT..."

# Run the root server in the foreground 
# The application has a --no-daemon flag
exec /opt/sentinel/sentinel --no-daemon -c ~/.sentinel/config.toml
