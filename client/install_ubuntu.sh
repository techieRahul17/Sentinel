#!/bin/bash

# Sentinel Client Installer for Ubuntu
# automated installer for lab environments

set -e

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

log_info() {
    echo -e "${GREEN}[INFO]${NC} $1"
}

log_warn() {
    echo -e "${YELLOW}[WARN]${NC} $1"
}

log_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

# Check for root
if [ "$EUID" -ne 0 ]; then
  log_error "Please run as root"
  exit 1
fi

# Configuration
INSTALL_DIR="/opt/sentinel"
SERVICE_NAME="sentinel-client"
SERVICE_USER="sentinel"
SOURCE_DIR="$(dirname "$0")/poc-rust" # Assuming script is in client/ and source is in client/poc-rust

# Verify source directory
if [ ! -d "$SOURCE_DIR" ]; then
    log_error "Source directory not found at $SOURCE_DIR"
    log_error "Please run this script from the client directory or ensure poc-rust exists."
    exit 1
fi

log_info "Starting Sentinel Client Installation..."

# 1. Install System Dependencies
log_info "Updating system and installing dependencies..."
apt-get update -qq
apt-get install -y -qq curl build-essential gcc pkg-config libssl-dev

# 2. Install Rust if not present
if ! command -v cargo &> /dev/null; then
    log_info "Rust not found. Installing Rust..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    source $HOME/.cargo/env
else
    log_info "Rust is already installed."
fi

# 3. Build the Client
log_info "Building Sentinel Client (Release mode)..."
cd "$SOURCE_DIR"
cargo build --release

BINARY_PATH="$SOURCE_DIR/target/release/sentinel-client"
if [ ! -f "$BINARY_PATH" ]; then
    log_error "Build failed. Binary not found at $BINARY_PATH"
    exit 1
fi

# 4. Create Service User
if id "$SERVICE_USER" &>/dev/null; then
    log_info "User $SERVICE_USER already exists."
else
    log_info "Creating user $SERVICE_USER..."
    useradd -r -s /bin/false "$SERVICE_USER"
fi

# 5. Install Files
log_info "Installing files to $INSTALL_DIR..."
# Use install to create directory with correct permissions
install -d -m 700 -o "$SERVICE_USER" -g "$SERVICE_USER" "$INSTALL_DIR"

if [ -f "$INSTALL_DIR/config.toml" ]; then
    log_warn "Config file already exists. Backing up to config.toml.bak"
    mv "$INSTALL_DIR/config.toml" "$INSTALL_DIR/config.toml.bak"
fi

# Install binary with 500 permissions (read/exec only for user)
install -m 500 -o "$SERVICE_USER" -g "$SERVICE_USER" "$BINARY_PATH" "$INSTALL_DIR/sentinel-client"

# 6. Configure Client ID
# Generate a unique ID based on hostname to avoid conflicts in lab
# Use sum of bytes or similar simple hash to fit in u32 if needed, 
# or just use a random number if hostname isn't sufficient.
# Here we use shasum of hostname, take first 8 hex chars (32 bit), convert to decimal.
HOST_HASH=$(echo "$HOSTNAME" | sha256sum | head -c 8)
CLIENT_ID=$((16#$HOST_HASH)) 

# Ensure CLIENT_ID fits in u32 (max 4294967295). 0xFFFFFFFF is 4294967295.
# The hex logic above is fine.

log_info "Generated unique Client ID: $CLIENT_ID (from hostname: $HOSTNAME)"

# Install config and patch Client ID
install -m 400 -o "$SERVICE_USER" -g "$SERVICE_USER" "config.toml" "$INSTALL_DIR/config.toml"

# Update client_id in the installed config
# We use sed to replace the line `client_id = "..."`
sed -i "s/client_id = \".*\"/client_id = \"$CLIENT_ID\"/" "$INSTALL_DIR/config.toml"

# 7. Create Systemd Service
log_info "Creating systemd service..."
cat > /etc/systemd/system/$SERVICE_NAME.service <<EOF
[Unit]
Description=Sentinel Client Service
After=network.target

[Service]
Type=simple
User=$SERVICE_USER
Group=$SERVICE_USER
WorkingDirectory=$INSTALL_DIR
ExecStart=$INSTALL_DIR/sentinel-client
Restart=always
RestartSec=10
# Send SIGINT to stop, which the Rust client handles via tokio::signal::ctrl_c (if implemented)
# or generic signal handling.
KillSignal=SIGINT
# Environment variables if needed
# Environment=RUST_LOG=info

[Install]
WantedBy=multi-user.target
EOF

# 7. Enable and Start Service
log_info "enabling and starting service..."
systemctl daemon-reload
systemctl enable $SERVICE_NAME
systemctl restart $SERVICE_NAME

# 8. Check Status
if systemctl is-active --quiet $SERVICE_NAME; then
    log_info "Installation Complete! Service is running."
    echo ""
    echo -e "   Logs: ${YELLOW}journalctl -u $SERVICE_NAME -f${NC}"
    echo -e "   Config: ${YELLOW}$INSTALL_DIR/config.toml${NC}"
    echo ""
else
    log_error "Service failed to start. Check logs with 'journalctl -u $SERVICE_NAME'"
    exit 1
fi
