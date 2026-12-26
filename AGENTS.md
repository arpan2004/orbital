# AGENTS.md

Instructions for coding agents (and people) working in this repository.
The full specification is `docs/ORBITAL_PROJECT.md`; read it before design work.

## What ORBITAL is
A space situational awareness platform: ingest orbital elements, propagate them
with SGP4, screen for close approaches, and show the results on a 3D globe.
It does **screening**, not collision avoidance or collision probability.

## Current state
| Part | State |
|---|---|
| Cargo workspace, six crates | Set up |
| `GET /health`, migrations run at API startup | Working |
| CelesTrak URL builder, separation distance | Working, tested |
| Fetching, parsing, storing elements | Not written (Phase 1) |
| SGP4 propagation (`Propagator` has no implementation) | Not written (Phase 2) |
| Globe | `cesium` installed, not wired in (Phase 3) |
| Screening search, Rayon, Criterion benchmarks | Not added (Phase 4) |
| Redis | Compose profile only (Phase 5) |

## The stack
| Layer | Technology | What it does here |
|---|---|---|
| Language | Rust (stable, edition 2024) | All backend and computation |
| Async runtime | Tokio | Runs network and database I/O |
| HTTP | Axum | Routes and shared state; WebSockets later |
| Serialization | Serde | JSON responses and provider records |
| Propagation | `sgp4` | Turns orbital elements into TEME position and velocity |
| Math | `nalgebra` | Vector operations |
| Time | `chrono` | UTC timestamps and windows |
| Database access | SQLx | Async queries and versioned migrations |
| Database | PostgreSQL 17 + PostGIS | Catalog, element history, runs, results |
| Local services | Docker Compose | Runs the database (port 5433) |
| Web | Next.js 16, React 19, TypeScript | Dashboard |
| Styling | Tailwind CSS 4 | UI styling |
| 3D | CesiumJS | Globe and trajectories |
| Planned | Rayon, Criterion.rs, Redis | Parallelism, benchmarks, caching |

## How data flows
CelesTrak -> `ingestion` -> PostgreSQL -> `propagation` / `screening` -> `api` -> web

The web app talks only to the API, never to the database or CelesTrak.

## Layout and boundaries
| Path | Responsibility | May depend on |
|---|---|---|
| `crates/common` | Shared API data types | no workspace crate |
| `crates/orbital-core` | Domain types, units, frames | no workspace crate |
| `crates/propagation` | SGP4 and frame conversion | `orbital-core` |
| `crates/ingestion` | CelesTrak client, parsing, validation | `orbital-core` |
| `crates/screening` | Close-approach search | `orbital-core` (and `propagation` when needed) |
| `crates/api` | HTTP, database, orchestration | any crate |
| `apps/web` | Frontend; see its own `AGENTS.md` | HTTP API only |
| `migrations` | SQL schema | |

It is a modular monolith. Do not add microservices, brokers or Kubernetes
without a demonstrated need.

## Commands (from the repository root)
    docker compose -f infrastructure/docker-compose.yml up -d --wait
    cargo run -p api                  # http://127.0.0.1:8080/health
    (cd apps/web && npm run dev)      # http://localhost:3000
    ./scripts/check.sh                # format, lint, test, web build

## Rules
- Units go in names (`_km`, `_km_s`). Times are UTC.
- SGP4 outputs TEME. Never mix it with Earth-fixed coordinates without an
  explicit, tested transformation.
- Every prediction carries element epoch, propagation time and freshness.
- Never call a screening result a collision probability.
- Catalog IDs can exceed five digits; prefer OMM (CSV or JSON) over TLE.
- CelesTrak: at most one download per 2-hour update; stop on any non-200
  response. Tests use saved fixtures, never the live service.
- Keep old element records. Never overwrite newer data with older data.
- Return `Result`; no `unwrap`/`expect` in production paths.
- Keep HTTP and SQL out of domain crates. Use explicit response types.
- Add a new migration rather than editing one that has been applied.

## Working with the author
Rust is a learning goal. Explain the concepts involved, keep changes small, and
do not write a whole roadmap phase unasked.
