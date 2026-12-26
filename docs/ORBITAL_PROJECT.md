# ORBITAL

## Space Situational Awareness & Orbital Conjunction Screening Platform

**Project type:** Full-stack aerospace software / orbital mechanics /
systems engineering\
**Status:** Planning and environment setup\
**Working name:** ORBITAL

------------------------------------------------------------------------

## 1. Project Overview

ORBITAL is a space situational awareness platform for tracking
Earth-orbiting objects, propagating their orbital trajectories,
screening for potentially dangerous close approaches, and visualizing
results in an interactive 3D environment.

The platform will ingest real orbital element data, calculate object
positions at selected times, identify candidate conjunctions, and
present the results through a web-based dashboard.

The project is intended to be both:

-   A useful, demonstrable software product.
-   A serious engineering learning project, with Rust as the primary
    backend language and a focus on correctness, performance, testing,
    and clear system boundaries.

### Core capabilities

1.  **Track:** Ingest and maintain orbital information for satellites
    and debris.
2.  **Propagate:** Calculate future positions and velocities using SGP4.
3.  **Screen:** Identify candidate close approaches between tracked
    objects.
4.  **Visualize:** Display Earth, objects, orbital paths, and screening
    results in 3D.
5.  **Explore:** Search objects and inspect their orbital information
    and data freshness.

### Scientific scope and limitations

ORBITAL's initial conjunction engine will perform **screening**, not
operational collision avoidance or definitive collision-probability
assessment.

A small predicted separation does not by itself establish that a
collision will occur. Reliable collision-risk assessment requires
additional information, particularly uncertainty and covariance data, as
well as appropriate encounter-plane analysis and validated methods.

The application must clearly distinguish: - Predicted object position. -
Candidate close approach. - Screening threshold. - Collision
probability, only if a future validated implementation supports it.

All predictions must display their source data epoch, propagation time,
and freshness.

------------------------------------------------------------------------

## 2. Technology Stack

  -----------------------------------------------------------------------
  Area                    Technology              Responsibility
  ----------------------- ----------------------- -----------------------
  Primary backend         Rust                    Core services and
  language                                        computation

  API framework           Axum                    HTTP API and WebSocket
                                                  endpoints

  Async runtime           Tokio                   Asynchronous I/O and
                                                  task execution

  Serialization           Serde                   JSON and data model
                                                  serialization

  Orbital propagation     `sgp4` crate            SGP4 propagation

  Mathematics             `nalgebra`              Vectors, matrices, and
                                                  numerical operations

  Time                    `chrono`                Timestamp and
                                                  time-window handling

  Parallel computation    Rayon                   CPU-parallel screening
                                                  workloads

  Frontend                Next.js + TypeScript    Web application

  3D visualization        CesiumJS                Globe, object
                                                  positions, and
                                                  trajectories

  Styling                 Tailwind CSS            UI styling

  Database                PostgreSQL              Persistent application
                                                  data

  Spatial database        PostGIS                 Spatial data support
  extension                                       and queries where
                                                  useful

  Cache / coordination    Redis                   Caching and
                                                  background-job
                                                  coordination when
                                                  needed

  Migrations              SQLx migrations or      Versioned database
                          equivalent              schema

  Local infrastructure    Docker Compose          Local database and
                                                  supporting services

  Testing                 Rust unit/integration   Correctness and
                          tests                   regression coverage

  API testing             HTTP integration tests  Endpoint behavior

  Performance             Criterion.rs            Benchmarks for
                                                  compute-intensive code
  -----------------------------------------------------------------------

### Architecture principle

Start with a **modular monolith**. Keep ingestion, orbital computation,
screening, and API concerns separated into Rust crates, but deploy them
together initially.

Do not introduce microservices, message brokers, or Kubernetes until
there is a demonstrated engineering need. The architecture should make
future extraction possible without imposing distributed-systems overhead
on the first milestone.

------------------------------------------------------------------------

## 3. High-Level Architecture

``` text
                         CelesTrak
                   GP / OMM orbital data
                            |
                            v
                 +----------------------+
                 | Rust Ingestion       |
                 | Fetch, parse,        |
                 | validate, normalize |
                 +----------------------+
                            |
                            v
                 +----------------------+
                 | PostgreSQL           |
                 | Object catalog       |
                 | Orbital elements     |
                 | Screening results   |
                 +----------------------+
                       |          |
                       v          v
              +-------------+  +----------------+
              | SGP4        |  | Conjunction    |
              | Propagation |  | Screening      |
              +-------------+  +----------------+
                       |          |
                       +-----+----+
                             |
                             v
                 +----------------------+
                 | Rust Axum API        |
                 | REST + WebSockets    |
                 +----------------------+
                             |
                             v
                 +----------------------+
                 | Next.js + CesiumJS   |
                 | Dashboard and 3D     |
                 | orbital visualization|
                 +----------------------+
```

### Main data flow

1.  The ingestion component retrieves orbital element data from the
    external provider.
2.  Incoming records are parsed and validated.
3.  Valid records are stored with their source, epoch, and retrieval
    metadata.
4.  The propagation engine calculates object states at requested
    timestamps.
5.  The screening engine identifies candidate pairs and evaluates their
    relative motion over a time window.
6.  The API exposes catalog, propagation, trajectory, and screening
    results.
7.  The frontend renders the globe, trajectories, object details, and
    alerts.

------------------------------------------------------------------------

## 4. Rust Workspace and Repository Structure

Use a Cargo workspace to separate domain logic from infrastructure and
application entry points.

``` text
orbital/
├── Cargo.toml
├── Cargo.lock
├── README.md
├── .gitignore
├── .env.example
│
├── apps/
│   └── web/
│       ├── app/
│       ├── components/
│       │   ├── globe/
│       │   ├── dashboard/
│       │   ├── objects/
│       │   └── conjunctions/
│       ├── hooks/
│       ├── lib/
│       └── package.json
│
├── crates/
│   ├── common/
│   │   └── src/
│   ├── orbital-core/
│   │   └── src/
│   ├── propagation/
│   │   └── src/
│   ├── ingestion/
│   │   └── src/
│   ├── screening/
│   │   └── src/
│   └── api/
│       └── src/
│
├── migrations/
│
├── infrastructure/
│   └── docker-compose.yml
│
├── docs/
│   ├── architecture.md
│   ├── data-sources.md
│   ├── orbital-mechanics.md
│   └── assumptions-and-limitations.md
│
└── scripts/
```

### Crate responsibilities

#### `common`

Shared identifiers, timestamps, API data-transfer types, and common
error types. Avoid turning this into a catch-all crate.

#### `orbital-core`

Domain models and mathematical primitives: - Catalog object
identifiers. - Orbital element records. - Position and velocity state
vectors. - Reference-frame and unit conventions. - Domain-level
validation.

#### `propagation`

Orbital state propagation: - SGP4 integration. - Propagation at
arbitrary timestamps. - Trajectory sampling. - Coordinate and
reference-frame conversions. - Propagation errors and validation.

#### `ingestion`

External data acquisition: - CelesTrak client. - OMM/JSON or CSV
parsing. - Input validation and normalization. - Provider rate-limit
handling. - Persistence of source records and retrieval metadata.

#### `screening`

Candidate conjunction analysis: - Candidate-pair generation. -
Time-window evaluation. - Relative position and velocity calculations. -
Closest-approach search. - Screening result generation. - Parallel
execution where beneficial.

#### `api`

Axum application: - REST routes. - WebSocket endpoints, if needed. -
Application state. - Database access and service orchestration. -
Request validation and response mapping.

------------------------------------------------------------------------

## 5. Data Sources and Ingestion

### Initial source: CelesTrak

Use CelesTrak GP data as the initial source for orbital elements.

Prefer modern OMM-compatible representations, such as JSON or CSV,
rather than designing the system exclusively around legacy TLE text
lines. Modern catalog identifiers and provider formats should be handled
without assuming that every identifier fits the legacy five-character
catalog-number field.

Reference: - https://celestrak.org/ -
https://celestrak.org/NORAD/documentation/gp-data-formats.php

### Ingestion requirements

The ingestion pipeline should:

-   Fetch only the object groups needed for the current milestone.
-   Respect the provider's published usage policy and rate limits.
-   Parse records into typed domain models.
-   Reject or quarantine malformed records.
-   Preserve source epoch and retrieval timestamp.
-   Avoid replacing newer records with older data.
-   Record ingestion failures and retry safely.
-   Make ingestion idempotent.

Do not repeatedly download the entire catalog for individual API
requests. Ingestion should be scheduled and cached.

### Initial target dataset

Begin with a small, useful dataset: - International Space Station. - A
handful of other active satellites. - A manageable sample of cataloged
debris.

Expand the catalog only after the ingestion and propagation pipeline is
correct.

------------------------------------------------------------------------

## 6. Orbital Propagation

### Initial propagation model: SGP4

Use the SGP4 model to propagate orbital elements to an object's position
and velocity at a specified time.

The propagation interface should be independent of the API and frontend.

Conceptual interface:

``` rust
pub struct StateVector {
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
}

pub trait Propagator {
    fn propagate(
        &self,
        object_id: &str,
        timestamp: DateTime<Utc>,
    ) -> Result<StateVector, PropagationError>;
}
```

This is an illustrative interface; implementation details should follow
the selected SGP4 crate's actual API and the project's chosen frame and
time conventions.

### Important correctness requirements

Document and test: - Units for every field. - Time scale and timestamp
conversion. - Orbital element epoch. - Reference frame of propagated
state vectors. - Coordinate transformations. - Behavior outside valid
propagation ranges. - Handling of decayed or stale objects.

Do not mix Earth-centered inertial and Earth-fixed coordinates without
an explicit transformation. The frontend's globe rendering must use a
clearly defined coordinate conversion.

### Initial milestone

For the ISS: 1. Retrieve its latest available orbital elements. 2. Parse
and validate the record. 3. Propagate to a selected timestamp. 4.
Propagate one hour after that timestamp. 5. Return position and velocity
with units, frame, and epoch metadata. 6. Add tests against trusted
reference cases.

------------------------------------------------------------------------

## 7. Conjunction Screening

### Goal

Identify pairs of objects whose propagated trajectories approach within
a configurable screening distance during a specified time interval.

For objects 1 and 2:

``` text
relative_position(t) = position_1(t) - position_2(t)

separation(t) = norm(relative_position(t))
```

The screening engine searches the selected time interval for local
minima in separation.

For each candidate event, record: - Object 1 identifier. - Object 2
identifier. - Time of closest approach (TCA). - Minimum separation. -
Relative velocity at TCA. - Screening threshold used. - Input orbital
element epochs. - Propagation interval and step settings. -
Algorithm/version metadata.

### Performance strategy

Do not blindly compare every object against every other object at every
time step as the catalog grows.

Develop this in stages: 1. Implement a straightforward, correct
baseline. 2. Benchmark it with representative datasets. 3. Add coarse
temporal or spatial filtering to generate candidate pairs. 4. Apply more
precise propagation and closest-approach refinement to candidates. 5.
Use Rayon to parallelize independent candidate evaluations. 6. Measure
throughput, memory use, and scaling.

### Scientific limitations

A screening threshold is a configurable filter, not a probability of
collision.

Do not label an alert as a collision probability unless a later
implementation incorporates appropriate uncertainty data and a validated
probability calculation. A future advanced phase may investigate
covariance propagation, encounter-plane methods, and close-approach
assessment.

------------------------------------------------------------------------

## 8. Frontend and User Experience

The frontend should feel like a professional space situational awareness
console.

### A. Overview dashboard

Display: - Number of catalog objects currently loaded. - Active
satellites and debris counts, when classification data supports them. -
Data freshness and last successful ingestion. - Recent screening runs. -
Candidate close approaches. - Processing status and system health.

### B. 3D orbital viewer

Use CesiumJS for: - Interactive Earth globe. - Object markers. - Object
selection. - Orbit and trajectory lines. - Time controls. - Search by
name or catalog identifier. - Object information panels.

Clearly distinguish actual observations or catalog-derived positions
from future propagated positions.

### C. Conjunction analysis

Display: - Candidate close approaches. - Closest approach distance. -
Time of closest approach. - Relative velocity. - Object identities. -
Input data epochs and freshness. - Screening threshold and algorithm
metadata.

### D. Object explorer

Provide: - Searchable object catalog. - Object metadata. - Latest
orbital element epoch. - Current propagated state. - Individual
trajectory visualization. - Historical orbital element records, when
available.

### Visual direction

-   Dark aerospace / mission-control aesthetic.
-   High-contrast data visualization.
-   Restrained use of warning colors.
-   Clear distinction between informational status and screening alerts.
-   Dense but readable technical tables and panels.

------------------------------------------------------------------------

## 9. API Design

Initial REST endpoints could include:

  Method   Endpoint                            Purpose
  -------- ----------------------------------- -----------------------------------
  GET      `/health`                           Service health
  GET      `/api/v1/objects`                   List and filter objects
  GET      `/api/v1/objects/{id}`              Object details
  GET      `/api/v1/objects/{id}/elements`     Latest orbital elements
  GET      `/api/v1/objects/{id}/state`        Propagated state at a timestamp
  GET      `/api/v1/objects/{id}/trajectory`   Sampled trajectory
  POST     `/api/v1/screenings`                Start a screening run
  GET      `/api/v1/screenings/{id}`           Screening run status and metadata
  GET      `/api/v1/conjunctions`              Query candidate close approaches
  GET      `/api/v1/ingestion/status`          Latest ingestion status

API responses should include units, reference frames, timestamps, and
data provenance wherever applicable.

Avoid exposing internal Rust types directly as public API contracts. Use
explicit request and response DTOs.

------------------------------------------------------------------------

## 10. Database Design

Initial logical entities:

### `objects`

-   Internal object ID.
-   External catalog identifier.
-   Object name.
-   Object type or classification, when available.
-   Source metadata.

### `orbital_elements`

-   Object ID.
-   Source epoch.
-   Element representation.
-   Parsed orbital parameters.
-   Provider/source.
-   Retrieval timestamp.
-   Validation status.

### `ingestion_runs`

-   Run ID.
-   Started and completed timestamps.
-   Provider.
-   Records fetched, accepted, rejected, and updated.
-   Status and error summary.

### `screening_runs`

-   Run ID.
-   Time window.
-   Screening threshold.
-   Algorithm version.
-   Input data snapshot or references.
-   Status and execution metadata.

### `conjunction_events`

-   Screening run ID.
-   Object IDs.
-   Time of closest approach.
-   Minimum separation.
-   Relative velocity.
-   Relevant input epochs.
-   Screening metadata.

Preserve historical orbital element records. Do not overwrite the only
copy of an object's previous orbital data.

------------------------------------------------------------------------

## 11. Development Roadmap

### Phase 1 --- Environment and orbital data pipeline

-   [ ] Install and verify Rust through Rustup.
-   [ ] Create Cargo workspace.
-   [ ] Create initial crates.
-   [ ] Add formatting, linting, and test commands.
-   [ ] Implement a CelesTrak data client.
-   [ ] Retrieve ISS orbital data.
-   [ ] Parse and validate the record.
-   [ ] Store the record in PostgreSQL.
-   [ ] Expose a basic object API.

**Deliverable:** A working Rust backend that ingests and serves real
orbital element data.

### Phase 2 --- Orbital propagation

-   [ ] Integrate SGP4.
-   [ ] Define state-vector and unit conventions.
-   [ ] Propagate the ISS to a selected timestamp.
-   [ ] Generate future state samples.
-   [ ] Validate against trusted test cases.
-   [ ] Expose state and trajectory endpoints.

**Deliverable:** A tested propagation engine.

### Phase 3 --- 3D visualization

-   [ ] Initialize Next.js application.
-   [ ] Integrate CesiumJS.
-   [ ] Render Earth.
-   [ ] Display tracked objects.
-   [ ] Render sampled trajectories.
-   [ ] Add object search and selection.
-   [ ] Add time controls.

**Deliverable:** An interactive 3D orbital viewer backed by real data.

### Phase 4 --- Conjunction screening

-   [ ] Implement baseline pair screening.
-   [ ] Calculate relative position and velocity.
-   [ ] Search for closest approaches.
-   [ ] Persist screening results.
-   [ ] Build candidate conjunction dashboard.
-   [ ] Add candidate filtering and ranking.
-   [ ] Benchmark and optimize.
-   [ ] Introduce parallel execution.

**Deliverable:** A working close-approach screening system.

### Phase 5 --- Advanced engineering

-   [ ] Historical orbit playback.
-   [ ] More efficient candidate generation.
-   [ ] Background screening jobs.
-   [ ] Redis caching where justified.
-   [ ] WebSocket progress updates.
-   [ ] Performance and load testing.
-   [ ] Investigate uncertainty and covariance modeling.
-   [ ] Document scientific assumptions and limitations.

**Deliverable:** A more complete, scalable space situational awareness
platform.

------------------------------------------------------------------------

## 12. Engineering Standards

The project should demonstrate sound engineering practices.

### Rust

-   Use stable Rust.
-   Run `cargo fmt --check`.
-   Run `cargo clippy` with warnings treated seriously.
-   Use `Result` for recoverable failures.
-   Avoid unnecessary `unwrap()` and `expect()` in production paths.
-   Keep domain logic separate from database and HTTP code.
-   Use explicit units and types where practical.
-   Document public interfaces.
-   Write unit and integration tests.

### Testing

Prioritize: - Parsing tests for provider data. - Invalid and stale input
tests. - SGP4 reference-case tests. - Coordinate transformation tests. -
Closest-approach algorithm tests. - API integration tests. - Database
migration tests. - Performance benchmarks.

### Observability

Track: - Ingestion duration and outcomes. - Data freshness. -
Propagation throughput. - Screening duration. - Number of candidate
pairs. - API latency and error rates.

### Documentation

Maintain: - Architecture decisions. - API contracts. - Data-source
documentation. - Coordinate-frame and unit conventions. - Scientific
assumptions. - Known limitations. - Benchmark methodology.

------------------------------------------------------------------------

## 13. Initial Success Criteria

The first meaningful end-to-end release should demonstrate:

1.  Real orbital data retrieved from CelesTrak.
2.  Data parsed and persisted by Rust.
3.  ISS state propagated using SGP4.
4.  Position and velocity returned with explicit units and frame
    metadata.
5.  Automated tests covering core calculations.
6.  A working API serving object and state information.
7.  A frontend capable of displaying the ISS on a 3D Earth.

The next release should add trajectory visualization and candidate
conjunction screening.

------------------------------------------------------------------------

## 14. Learning Objectives

Rust is a central learning goal, not merely an implementation detail.

  Rust concept              Project application
  ------------------------- ----------------------------------------
  Ownership and borrowing   Processing and sharing orbital records
  Structs and enums         Domain models and state representation
  Traits and generics       Propagation abstractions
  Error handling            Ingestion and computation failures
  Async/await               Network ingestion and Axum
  Tokio                     Asynchronous service execution
  Channels                  Background task communication
  Concurrency               Parallel candidate screening
  Lifetimes                 Shared references and API data
  Testing                   Mathematical and service correctness
  Profiling                 Computational optimization

The intention is to understand the language by implementing real
components, not by blindly generating code.

------------------------------------------------------------------------

## 15. Project Principles

1.  **Correctness before visualization.** A beautiful globe is not
    useful if its underlying orbital data is wrong.
2.  **Real data over fabricated demos.** Use genuine orbital element
    data and clearly label simulated or derived values.
3.  **Measure before optimizing.** Establish a correct baseline,
    benchmark it, and then improve performance.
4.  **Modular monolith first.** Introduce distributed services only when
    the workload or architecture justifies them.
5.  **Scientific honesty.** Clearly communicate uncertainty, data
    freshness, coordinate frames, and model limitations.
6.  **Learn through implementation.** Rust concepts should be
    encountered and understood as the project evolves.
7.  **Document decisions.** Record why important technical and
    scientific choices were made.

------------------------------------------------------------------------

## 16. Reference Resources

-   CelesTrak: https://celestrak.org/
-   CelesTrak GP data formats:
    https://celestrak.org/NORAD/documentation/gp-data-formats.php
-   Rust documentation: https://doc.rust-lang.org/book/
-   Cargo documentation: https://doc.rust-lang.org/cargo/
-   Axum: https://docs.rs/axum/latest/axum/
-   Tokio: https://tokio.rs/
-   SGP4 Rust crate: https://crates.io/crates/sgp4
-   Nalgebra: https://nalgebra.org/
-   Rayon: https://docs.rs/rayon/latest/rayon/
-   CesiumJS: https://cesium.com/learn/cesiumjs-learn/
-   PostgreSQL: https://www.postgresql.org/docs/
-   PostGIS: https://postgis.net/documentation/
-   NASA conjunction assessment: https://www.nasa.gov/cara/

------------------------------------------------------------------------

**Current next step:** Finish Rustup toolchain setup, initialize the
Cargo workspace, and implement the first ISS orbital-data ingestion
path.
