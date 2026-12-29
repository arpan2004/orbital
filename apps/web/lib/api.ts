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
