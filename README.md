# ORBITAL

Orbital conjunction screening platform. See `AGENTS.md` for the stack and rules.

## Setup (macOS)
1. `xcode-select --install`
2. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`,
   then open a new terminal. Already installed: `rustup update stable`.
3. Install Node.js 24 LTS (https://nodejs.org) and Docker Desktop
   (https://www.docker.com/products/docker-desktop/), then start Docker.
4. From this folder:

       cp .env.example .env
       docker compose -f infrastructure/docker-compose.yml up -d --wait
       cargo run -p api

5. In a second terminal: `curl http://127.0.0.1:8080/health`
6. Then: `cd apps/web && npm ci && npm run dev` and open http://localhost:3000
