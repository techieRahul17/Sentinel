#!/bin/bash
set -e

# Generate config.toml based on passed environment variables
cat <<EOF > /opt/sentinel/config.toml
client_id = "$CLIENT_ID"
root_ip = "$ROOT_IP"
root_port = $ROOT_PORT
heartbeat_interval = $HEARTBEAT_INTERVAL
EOF

echo "Starting Sentinel Client with ID $CLIENT_ID against Root $ROOT_IP:$ROOT_PORT..."
exec /opt/sentinel/sentinel-client
