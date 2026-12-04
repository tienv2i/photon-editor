# Photon Editor — Build, Install, Install-Dev & Verification Entrypoint

_default:
    @just --list

# List registered applications, selective Cargo packages, binaries, and per-app config paths
apps:
    python3 scripts/app.py list

# Build Photon Editor in debug mode
build app="photon-editor-v2" *args:
    python3 scripts/app.py build {{app}} {{args}}

# Build Photon Editor in optimized release mode
build-release app="photon-editor-v2" *args:
    python3 scripts/app.py build {{app}} --release {{args}}

# Build headless + CLI only (0% GUI crates compiled)
build-headless app="photon-editor-v2" *args:
    python3 scripts/app.py build {{app}} --role headless {{args}}

# Build lightweight CLI controller only
build-cli app="photon-editor-v2" *args:
    python3 scripts/app.py build {{app}} --role cli {{args}}

# Build unified L1 Code Mode MCP gateway (`photon-mcp`, 0% GUI/decoder/L3 deps)
build-mcp *args:
    cargo build -p fw-mcp --bin photon-mcp {{args}}

# Run tests selectively for an app (or all)
test app="all" *args:
    python3 scripts/app.py test {{app}} {{args}}

# Run an app binary (gui | headless | cli) forwarding trailing arguments
run app="photon-editor-v2" *args:
    python3 scripts/app.py run {{app}} {{args}}

# Fast dev workflow: build debug and run in isolated dev profile
dev app="photon-editor-v2" *args:
    python3 scripts/app.py dev {{app}} {{args}}

# Build release and install Prod channel into PREFIX (default: /usr/local)
install app="photon-editor-v2" *args:
    python3 scripts/app.py install {{app}} {{args}}

# Build release and install Prod channel into ~/.local (no sudo)
install-user app="photon-editor-v2" *args:
    python3 scripts/app.py install {{app}} --user {{args}}

# Fast incremental side-by-side Dev install (-dev) into ~/.local (no sudo, preserves Prod)
install-dev app="photon-editor-v2" *args:
    python3 scripts/app.py install-dev {{app}} {{args}}

# Instant re-stage of -dev wrapper & .Dev.desktop without running cargo build (~25 ms)
relink-dev app="photon-editor-v2" *args:
    python3 scripts/app.py install-dev {{app}} --skip-build {{args}}

# Uninstall Prod channel from PREFIX (default: /usr/local)
uninstall app="photon-editor-v2" *args:
    python3 scripts/app.py uninstall {{app}} {{args}}

# Uninstall Prod channel from ~/.local
uninstall-user app="photon-editor-v2" *args:
    python3 scripts/app.py uninstall {{app}} --user {{args}}

# Uninstall side-by-side Dev channel (-dev) from ~/.local
uninstall-dev app="photon-editor-v2" *args:
    python3 scripts/app.py uninstall-dev {{app}} --user {{args}}

# Show resolved config.json and ui_state.json paths
config-path profile="prod":
    cargo run -q -p editor-cli -- --profile {{profile}} --pretty config path

# Increment workspace phase version by +1 step
bump-phase *args:
    python3 scripts/bump_version.py {{args}}

# Run all L3 architectural dependency gates, formatting, clippy, and unit/integration tests
check:
    python3 scripts/check_deps.py
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
