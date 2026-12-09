default:
	@just --list

check:
	cargo test && cargo clippy --all-targets -- -D warnings

sync:
	cargo install --path . --root "$HOME/.local" --bin pafi
	"$HOME/.local/bin/pafi" --version
