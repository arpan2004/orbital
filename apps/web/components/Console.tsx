"use client";

import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import ConjunctionDashboard from "@/components/conjunctions/ConjunctionDashboard";
import OrbitalGlobe from "@/components/globe/OrbitalGlobe";
import TimeControls from "@/components/globe/TimeControls";
import ObjectCatalog from "@/components/objects/ObjectCatalog";
import StatePanel from "@/components/objects/StatePanel";
import {
  ApiError,
  fetchHealth,
  fetchObjects,
  fetchState,
  fetchTrajectory,
  type ConjunctionEventResponse,
  type HealthResponse,
  type ObjectSummary,
  type StateResponse,
  type TrajectoryResponse,
} from "@/lib/api";
import { utcClock } from "@/lib/format";
import { sampleTrajectoryState } from "@/lib/interpolate";
import { MAX_OFFSET_MINUTES, MIN_OFFSET_MINUTES, TRAJECTORY_MINUTES } from "@/lib/time";

const PLAY_SPEED = 60; // simulation seconds per real second
const RENDER_STEP_SECONDS = 30; // SGP4 sample spacing; globe interpolates between samples

function wholeSecondNow(): number {
  return Math.floor(Date.now() / 1000) * 1000;
}

function clampOffsetMs(offsetMs: number): number {
  return Math.min(MAX_OFFSET_MINUTES * 60_000, Math.max(MIN_OFFSET_MINUTES * 60_000, offsetMs));
}

// Live UTC clock as an external store: no synchronous setState in effects,
// and the server snapshot is empty so hydration cannot drift.
let clockSnapshot = "";
const clockListeners = new Set<() => void>();
let clockTimer: ReturnType<typeof setInterval> | null = null;

function subscribeClock(listener: () => void): () => void {
  clockListeners.add(listener);
  if (!clockTimer) {
    clockSnapshot = new Date().toISOString();
    clockTimer = setInterval(() => {
      clockSnapshot = new Date().toISOString();
      for (const notify of clockListeners) notify();
    }, 1000);
  }
  return () => {
    clockListeners.delete(listener);
    if (clockListeners.size === 0 && clockTimer) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  };
}

function errorMessage(cause: unknown): string {
  if (cause instanceof ApiError) {
    return `${cause.message}. Ensure the ORBITAL API is running on port 8080.`;
  }
  return cause instanceof Error ? cause.message : "Unexpected request failure";
}

export default function Console() {
  const clockIso = useSyncExternalStore(
    subscribeClock,
    () => clockSnapshot,
    () => "",
  );
  // null means "follow live time"; a value is a user-selected anchor time.
  const [anchorMs, setAnchorMs] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
  // Throttled label time while playing; globe animates imperatively via refs.
  const [playLabelIso, setPlayLabelIso] = useState<string | null>(null);
  const playBaseMsRef = useRef<number>(0);
  const playStartedAtRef = useRef<number>(0);
  const playingRef = useRef(playing);
  const anchorRef = useRef(anchorMs);
  useEffect(() => {
    playingRef.current = playing;
    anchorRef.current = anchorMs;
  }, [playing, anchorMs]);

  const [objects, setObjects] = useState<ObjectSummary[]>([]);
  const [health, setHealth] = useState<HealthResponse | null>(null);
  const [stateSnapshot, setStateSnapshot] = useState<{
    iso: string;
    values: Record<number, StateResponse>;
  }>({ iso: "", values: {} });
  const [trajectorySnapshot, setTrajectorySnapshot] = useState<{
    iso: string;
    catalogId: number;
    data: TrajectoryResponse;
  } | null>(null);
  const [selectedCatalogId, setSelectedCatalogId] = useState<number | null>(null);
  const [selectedEventId, setSelectedEventId] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const controller = new AbortController();
    Promise.allSettled([
      fetchHealth(controller.signal),
      fetchObjects(controller.signal),
    ]).then(([healthResult, objectsResult]) => {
      if (controller.signal.aborted) return;
      if (healthResult.status === "fulfilled") setHealth(healthResult.value);
      if (objectsResult.status === "fulfilled") {
        setObjects(objectsResult.value);
        setSelectedCatalogId(objectsResult.value[0]?.catalog_id ?? null);
      } else {
        setError(errorMessage(objectsResult.reason));
      }
      setLoading(false);
    });
    return () => controller.abort();
  }, []);

  const nowMs = clockIso ? Date.parse(clockIso) : 0;

  // Stable fetch anchor. During playback this does NOT change every frame.
  // In live mode, quantize to 60s to avoid refetching every second; the globe
  // interpolates smoothly from the fetched SGP4 trajectory window.
  const fetchIso = useMemo(() => {
    if (anchorMs === null) {
      return clockIso ? `${clockIso.slice(0, 16)}:00Z` : "";
    }
    const quantized =
      Math.floor(anchorMs / (RENDER_STEP_SECONDS * 1000)) * (RENDER_STEP_SECONDS * 1000);
    return new Date(quantized).toISOString();
  }, [anchorMs, clockIso]);

  // Fetch real SGP4 states for all objects at the stable anchor.
  useEffect(() => {
    if (!fetchIso || objects.length === 0) return;
    const controller = new AbortController();
    Promise.allSettled(
      objects.map((object) =>
        fetchState(object.catalog_id, fetchIso, controller.signal),
      ),
    ).then((results) => {
      if (controller.signal.aborted) return;
      const values: Record<number, StateResponse> = {};
      for (const result of results) {
        if (result.status === "fulfilled") values[result.value.catalog_id] = result.value;
      }
      setStateSnapshot({ iso: fetchIso, values });
    });
    return () => controller.abort();
  }, [objects, fetchIso]);

  // Fetch a trajectory window once per anchor/selection. Playback interpolates locally.
  useEffect(() => {
    if (!fetchIso || selectedCatalogId === null) return;
    const controller = new AbortController();
    const endIso = new Date(
      new Date(fetchIso).getTime() + TRAJECTORY_MINUTES * 60_000,
    ).toISOString();
    fetchTrajectory(selectedCatalogId, fetchIso, endIso, RENDER_STEP_SECONDS, controller.signal)
      .then((data) => {
        if (!controller.signal.aborted) {
          setTrajectorySnapshot({ iso: fetchIso, catalogId: selectedCatalogId, data });
        }
      })
      .catch((cause) => {
        if (!controller.signal.aborted) setError(errorMessage(cause));
      });
    return () => controller.abort();
  }, [fetchIso, selectedCatalogId]);

  // Current simulation time for the globe. No React state updates per frame.
  const getSimTimeMs = useCallback(() => {
    const anchor = anchorRef.current;
    if (anchor === null) return Date.now();
    if (!playingRef.current) return anchor;
    const elapsedMs = performance.now() - playStartedAtRef.current;
    const raw = playBaseMsRef.current + elapsedMs * PLAY_SPEED;
    const min = Date.now() + MIN_OFFSET_MINUTES * 60_000;
    const max = Date.now() + MAX_OFFSET_MINUTES * 60_000;
    if (raw > max) {
      playBaseMsRef.current = min;
      playStartedAtRef.current = performance.now();
      return min;
    }
    if (raw < min) return min;
    return raw;
  }, []);

  useEffect(() => {
    if (!playing) return;
    playBaseMsRef.current = anchorRef.current ?? wholeSecondNow();
    playStartedAtRef.current = performance.now();
    const id = setInterval(() => {
      const ms = getSimTimeMs();
      const max = Date.now() + MAX_OFFSET_MINUTES * 60_000;
      if (ms >= max) {
        setPlaying(false);
        setAnchorMs(max);
        setPlayLabelIso(null);
        return;
      }
      setPlayLabelIso(new Date(ms).toISOString());
    }, 250);
    return () => clearInterval(id);
  }, [playing, getSimTimeMs]);

  const displayStateMs =
    playing && playLabelIso ? Date.parse(playLabelIso) : anchorMs;
  const offsetMinutes =
    displayStateMs === null || nowMs === 0
      ? 0
      : Math.round((displayStateMs - nowMs) / 60_000);

  const handleOffsetChange = useCallback((minutes: number) => {
    setPlaying(false);
    setPlayLabelIso(null);
    setSelectedEventId(null);
    const clamped = Math.min(MAX_OFFSET_MINUTES, Math.max(MIN_OFFSET_MINUTES, minutes));
    setAnchorMs(wholeSecondNow() + clamped * 60_000);
  }, []);

  const handleStep = useCallback((deltaMinutes: number) => {
    setPlaying(false);
    setPlayLabelIso(null);
    setSelectedEventId(null);
    const now = wholeSecondNow();
    const base = anchorMs ?? now;
    const nextOffset = clampOffsetMs(base - now + deltaMinutes * 60_000);
    setAnchorMs(now + nextOffset);
  }, [anchorMs]);

  const handleResetNow = useCallback(() => {
    setPlaying(false);
    setPlayLabelIso(null);
    setSelectedEventId(null);
    setAnchorMs(null);
  }, []);

  // Jump the console to the candidate's TCA and select one of the pair.
  const handleInspectEvent = useCallback((event: ConjunctionEventResponse) => {
    setPlaying(false);
    setPlayLabelIso(null);
    setSelectedEventId(event.id);
    setAnchorMs(Date.parse(event.time_of_closest_approach));
    setSelectedCatalogId(event.catalog_id_a);
  }, []);

  const handleTogglePlay = useCallback(() => {
    if (!playing) {
      setSelectedEventId(null);
      const start = anchorRef.current ?? wholeSecondNow();
      setAnchorMs(start);
      playBaseMsRef.current = start;
      playStartedAtRef.current = performance.now();
      setPlayLabelIso(new Date(start).toISOString());
      setPlaying(true);
      return;
    }
    // Freeze on the same quantized sample boundary used for API fetches so the
    // panel and globe agree without a snap on the next state refresh.
    const stepMs = RENDER_STEP_SECONDS * 1000;
    const frozen = Math.floor(getSimTimeMs() / stepMs) * stepMs;
    setAnchorMs(frozen);
    setPlayLabelIso(null);
    setPlaying(false);
  }, [playing, getSimTimeMs]);

  const selectedObject = useMemo(
    () => objects.find((object) => object.catalog_id === selectedCatalogId) ?? null,
    [objects, selectedCatalogId],
  );
  const trajectory =
    trajectorySnapshot &&
    trajectorySnapshot.iso === fetchIso &&
    trajectorySnapshot.catalogId === selectedCatalogId
      ? trajectorySnapshot.data
      : null;
  const trajectoryLoading =
    fetchIso !== "" &&
    selectedCatalogId !== null &&
    trajectory === null;
  const anchorState =
    selectedCatalogId === null ? null : (stateSnapshot.values[selectedCatalogId] ?? null);
  // Panel follows the selected object's interpolated state during playback.
  const selectedState =
    playing && anchorState && trajectory && playLabelIso
      ? (sampleTrajectoryState(trajectory.samples, Date.parse(playLabelIso)) ?? anchorState)
      : anchorState;
  const databaseUp = health?.status === "ok" && health.database === "up";
  const selectedIso =
    playing && playLabelIso
      ? playLabelIso
      : anchorMs !== null
        ? new Date(anchorMs).toISOString()
        : (fetchIso || "1970-01-01T00:00:00Z");

  return (
    <div className="flex min-h-screen flex-col bg-background text-foreground lg:h-screen">
      <header className="flex h-12 shrink-0 items-center justify-between gap-3 border-b border-border bg-surface px-4">
        <div className="flex items-center gap-3">
          <span className="font-mono text-sm font-semibold tracking-[0.25em]">
            ORBITAL
          </span>
          <span className="hidden font-mono text-[11px] uppercase tracking-wider text-secondary sm:inline">
            Space situational awareness
          </span>
        </div>
        <div className="flex items-center gap-4 font-mono text-[11px] text-secondary">
          <span className="flex items-center gap-2">
            <span
              className={`inline-block h-2 w-2 rounded-full ${
                databaseUp
                  ? "bg-success"
                  : health
                    ? "bg-warning"
                    : "bg-secondary"
              }`}
            />
            {databaseUp ? "API / DB UP" : health ? "DEGRADED" : "CONNECTING"}
          </span>
          <span className="tabular-nums text-foreground">
            {clockIso ? utcClock(clockIso) : "--:--:--Z"}
          </span>
        </div>
      </header>

      {error && (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 border-b border-destructive/40 bg-destructive/10 px-4 py-2 font-mono text-xs text-destructive"
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            aria-label="Dismiss error"
            className="cursor-pointer rounded-sm px-1.5 py-0.5 text-destructive transition-colors duration-150 hover:bg-destructive/20"
          >
            Dismiss
          </button>
        </div>
      )}

      <main className="grid min-h-0 flex-1 grid-cols-1 lg:grid-cols-[280px_minmax(0,1fr)_320px]">
        <aside className="order-2 flex min-h-0 flex-col border-t border-border lg:order-1 lg:border-t-0 lg:border-r">
          <ObjectCatalog
            objects={objects}
            selectedCatalogId={selectedCatalogId}
            loading={loading}
            onSelect={(id) => {
              setPlaying(false);
              setPlayLabelIso(null);
              setSelectedEventId(null);
              setSelectedCatalogId(id);
            }}
          />
        </aside>

        <section className="order-1 flex min-h-[52vh] flex-col lg:order-2 lg:min-h-0">
          <TimeControls
            selectedIso={selectedIso}
            offsetMinutes={offsetMinutes}
            playing={playing}
            disabled={objects.length === 0}
            onOffsetChange={handleOffsetChange}
            onStep={handleStep}
            onTogglePlay={handleTogglePlay}
            onResetNow={handleResetNow}
          />
          <div className="relative min-h-[45vh] min-w-0 flex-1 lg:min-h-0">
            <OrbitalGlobe
              objects={objects}
              anchorStates={stateSnapshot.values}
              selectedCatalogId={selectedCatalogId}
              trajectory={trajectory}
              trajectoryLoading={trajectoryLoading}
              playing={playing}
              getSimTimeMs={getSimTimeMs}
              onSelectObject={(id) => {
                setPlaying(false);
                setPlayLabelIso(null);
                setSelectedEventId(null);
                setSelectedCatalogId(id);
              }}
            />
          </div>
          <ConjunctionDashboard
            objectsReady={objects.length > 0}
            selectedEventId={selectedEventId}
            onInspectEvent={handleInspectEvent}
          />
        </section>

        <aside className="order-3 min-h-0 border-t border-border lg:border-t-0 lg:border-l">
          <StatePanel
            object={selectedObject}
            state={selectedState}
            trajectory={trajectory}
            loading={loading}
          />
        </aside>
      </main>
    </div>
  );
}
