"""Files the demos edit. They are plain, realistic, and contain no real secrets."""

SERVER_TOML = '''# Relay service (staging)

[server]
listen = "0.0.0.0:8080"
workers = 4
timeout_ms = 1500

[logging]
level = "info"
format = "compact"
file = "/var/log/relay.log"

[upstream]
host = "api.staging.internal"
port = 443
tls = true
retries = 3
'''

DEPLOY_SH = '''#!/usr/bin/env bash
# Deploy relay to staging
set -euo pipefail

APP_NAME="relay"
APP_ENV="staging"
HOST="deploy@staging.example.com"
RELEASE_DIR="/srv/${APP_NAME}/releases"

echo "Deploying ${APP_NAME} to ${APP_ENV}"
cargo build --release
rsync -az "target/release/${APP_NAME}" "${HOST}:${RELEASE_DIR}/"
ssh "${HOST}" "sudo systemctl restart ${APP_NAME}"
echo "Done: ${APP_ENV} is up to date"
'''

ENV_FILE = '''APP_ENV=staging
PORT=8080
DATABASE_URL=postgres://relay:change-me@localhost:5432/relay
REDIS_URL=redis://localhost:6379/0
LOG_LEVEL=info
'''

MAIN_RS = '''use std::net::TcpListener;

fn main() -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:8080")?;
    println!("relay listening on {}", listener.local_addr()?);
    for stream in listener.incoming() {
        let stream = stream?;
        handle(stream);
    }
    Ok(())
}
'''

NOTES_MD = '''# Relay

Small TCP relay. See `server.toml` for settings.
'''

FILES = {
    "webapp/server.toml": SERVER_TOML,
    "webapp/deploy.sh": DEPLOY_SH,
    "webapp/.env": ENV_FILE,
    "webapp/notes.md": NOTES_MD,
    "webapp/src/main.rs": MAIN_RS,
}
