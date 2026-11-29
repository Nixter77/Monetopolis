# Monetopolis — start here

Read `AGENTS.md` first (rules, commands, layout), then `HANDOFF.md` (status, open decisions D-1…D-8, D-V2-*), then `docs/ROADMAP.md`.
`GDD.md` is the design source of truth — never edit it.
Owner (nixter) speaks Russian: answer and write UI text in Russian.

## Mac quick start
```bash
cd ~/gemini_projekts/mometopolis/app
cargo test                                   # must stay green
cargo run --release                          # native window
rustup target add wasm32-unknown-unknown     # once, before ./build.sh
./build.sh && cd dist && python3 -m http.server 8000   # stop it when done
```
No git init, no deploy, no secrets unless nixter asks.
