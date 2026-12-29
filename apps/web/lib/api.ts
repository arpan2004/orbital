// Browser-side API client. Requests go to /api/* and are proxied by next.config.ts.

export type FrameName = "teme" | "ecef";

export interface HealthResponse {
  status: string;
  database: string;
}

export interface ObjectSummary {
  catalog_id: number;
  name: string;
  object_type: string | null;
  source: string;
}

export interface StateResponse {
  catalog_id: number;
  frame: FrameName;
  position_km: [number, number, number];
  velocity_km_s: [number, number, number];
  time_utc: string;
  element_epoch_utc: string;
  element_age_seconds: number;
  minutes_since_epoch: number;
  source: string;
}

export interface TrajectoryResponse {
  catalog_id: number;
  frame: FrameName;
  source: string;
  step_seconds: number;
  samples: StateResponse[];
}

export interface ScreeningRunRequest {
  start_utc?: string;
  end_utc?: string;
  step_seconds?: number;
  threshold_km?: number;
}

export interface ScreeningRunResponse {
  id: number;
  started_at: string;
  completed_at: string | null;
  window_start: string;
  window_end: string;
  step_seconds: number;
  threshold_km: number;
  algorithm_version: string;
  frame: FrameName;
  source: string;
  objects_screened: number;
  pairs_evaluated: number;
  candidates_found: number;
  status: string;
  duration_ms: number | null;
  events_truncated: boolean;
  error_summary: string | null;
}

export interface ConjunctionEventResponse {
  id: number;
  screening_run_id: number;
  catalog_id_a: number;
  name_a: string;
  catalog_id_b: number;
  name_b: string;
  time_of_closest_approach: string;
  min_separation_km: number;
  relative_velocity_km_s: number;
  element_epoch_a: string;
  element_epoch_b: string;
  threshold_km: number;
  algorithm_version: string;
  shared_elements: boolean;
}

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

async function getJson<T>(path: string, signal?: AbortSignal): Promise<T> {
  const response = await fetch(path, { signal, cache: "no-store" });
  if (!response.ok) {
    throw new ApiError(`${response.status} ${response.statusText} on ${path}`, response.status);
  }
  return (await response.json()) as T;
}

export function fetchHealth(signal?: AbortSignal): Promise<HealthResponse> {
  return getJson<HealthResponse>("/health", signal);
}

export function fetchObjects(signal?: AbortSignal): Promise<ObjectSummary[]> {
  return getJson<ObjectSummary[]>("/api/v1/objects", signal);
}

export function fetchState(
  catalogId: number,
  timeUtc: string,
  signal?: AbortSignal,
): Promise<StateResponse> {
  const params = new URLSearchParams({ time: timeUtc, frame: "ecef" });
  return getJson<StateResponse>(`/api/v1/objects/${catalogId}/state?${params}`, signal);
}

export function fetchTrajectory(
  catalogId: number,
  startUtc: string,
  endUtc: string,
  stepSeconds = 60,
  signal?: AbortSignal,
): Promise<TrajectoryResponse> {
  const params = new URLSearchParams({
    start: startUtc,
    end: endUtc,
    step_seconds: String(stepSeconds),
    frame: "ecef",
  });
  return getJson<TrajectoryResponse>(`/api/v1/objects/${catalogId}/trajectory?${params}`, signal);
}

export function fetchScreeningRuns(
  limit = 10,
  signal?: AbortSignal,
): Promise<ScreeningRunResponse[]> {
  return getJson<ScreeningRunResponse[]>(`/api/v1/screenings?limit=${limit}`, signal);
}

export function startScreening(
  request: ScreeningRunRequest = {},
  signal?: AbortSignal,
): Promise<ScreeningRunResponse> {
  return postJson<ScreeningRunResponse>("/api/v1/screenings", request, signal);
}

export interface ConjunctionQuery {
  run_id?: number;
  max_separation_km?: number;
  limit?: number;
}

export function fetchConjunctions(
  query: ConjunctionQuery = {},
  signal?: AbortSignal,
): Promise<ConjunctionEventResponse[]> {
  const params = new URLSearchParams();
  if (query.run_id !== undefined) params.set("run_id", String(query.run_id));
  if (query.max_separation_km !== undefined) {
    params.set("max_separation_km", String(query.max_separation_km));
  }
  if (query.limit !== undefined) params.set("limit", String(query.limit));
  const suffix = params.toString();
  return getJson<ConjunctionEventResponse[]>(
    `/api/v1/conjunctions${suffix ? `?${suffix}` : ""}`,
    signal,
  );
}

async function postJson<T>(
  path: string,
  body: unknown,
  signal?: AbortSignal,
): Promise<T> {
  const response = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
    signal,
    cache: "no-store",
  });
  if (!response.ok) {
    throw new ApiError(`${response.status} ${response.statusText} on ${path}`, response.status);
  }
  return (await response.json()) as T;
}
