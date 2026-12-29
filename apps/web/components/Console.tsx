"use client";

import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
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
  type HealthResponse,
  type ObjectSummary,
  type StateResponse,
  type TrajectoryResponse,
} from "@/lib/api";
import { utcClock } from "@/lib/format";

const TRAJECTORY_MINUTES = 90;
const MIN_OFFSET_MINUTES = -60;
const MAX_OFFSET_MINUTES = 120;
const STEP_MINUTES = 5;

function wholeSecondNow(): number {
  return Math.floor(Date.now() / 1000) * 1000;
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
  // null means "follow live time"; any value is an offset selected by the user.
  const [selectedTimeMs, setSelectedTimeMs] = useState<number | null>(null);
  const [playing, setPlaying] = useState(false);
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

  // Second-aligned fetch time avoids refetching on every render while live.
  const selectedIso = useMemo(
    () =>
      selectedTimeMs === null
        ? clockIso
          ? `${clockIso.slice(0, 19)}Z`
          : ""
        : new Date(selectedTimeMs).toISOString(),
    [selectedTimeMs, clockIso],
  );

  useEffect(() => {
    if (!selectedIso || objects.length === 0) return;
    const controller = new AbortController();
    Promise.allSettled(
      objects.map((object) =>
        fetchState(object.catalog_id, selectedIso, controller.signal),
      ),
    ).then((results) => {
      if (controller.signal.aborted) return;
      const values: Record<number, StateResponse> = {};
      for (const result of results) {
        if (result.status === "fulfilled") values[result.value.catalog_id] = result.value;
      }
      setStateSnapshot({ iso: selectedIso, values });
    });
    return () => controller.abort();
  }, [objects, selectedIso]);

  useEffect(() => {
    if (!selectedIso || selectedCatalogId === null) return;
    const controller = new AbortController();
    const endIso = new Date(
      new Date(selectedIso).getTime() + TRAJECTORY_MINUTES * 60_000,
    ).toISOString();
    fetchTrajectory(selectedCatalogId, selectedIso, endIso, controller.signal)
      .then((data) => {
        if (!controller.signal.aborted) {
          setTrajectorySnapshot({ iso: selectedIso, catalogId: selectedCatalogId, data });
        }
      })
      .catch((cause) => {
        if (!controller.signal.aborted) setError(errorMessage(cause));
      });
    return () => controller.abort();
  }, [selectedIso, selectedCatalogId]);

  useEffect(() => {
    if (!playing) return;
    const timer = setInterval(() => {
      setSelectedTimeMs((previous) => {
        const now = wholeSecondNow();
        const next = (previous ?? now) + STEP_MINUTES * 60_000;
        return next > now + MAX_OFFSET_MINUTES * 60_000
          ? now + MIN_OFFSET_MINUTES * 60_000
          : next;
      });
    }, 500);
    return () => clearInterval(timer);
  }, [playing]);

  const nowMs = clockIso ? Date.parse(clockIso) : 0;
  const offsetMinutes =
    selectedTimeMs === null || nowMs === 0
      ? 0
      : Math.round((selectedTimeMs - nowMs) / 60_000);

  const handleOffsetChange = useCallback((minutes: number) => {
    setPlaying(false);
    const clamped = Math.min(MAX_OFFSET_MINUTES, Math.max(MIN_OFFSET_MINUTES, minutes));
    setSelectedTimeMs(wholeSecondNow() + clamped * 60_000);
  }, []);

  const handleStep = useCallback((deltaMinutes: number) => {
    setPlaying(false);
    const now = wholeSecondNow();
    const base = selectedTimeMs ?? now;
    const next = Math.min(
      MAX_OFFSET_MINUTES * 60_000,
      Math.max(MIN_OFFSET_MINUTES * 60_000, (base - now) + deltaMinutes * 60_000),
    );
    setSelectedTimeMs(now + next);
  }, [selectedTimeMs]);

  const handleResetNow = useCallback(() => {
    setPlaying(false);
    setSelectedTimeMs(null);
  }, []);

  const selectedObject = useMemo(
    () => objects.find((object) => object.catalog_id === selectedCatalogId) ?? null,
    [objects, selectedCatalogId],
  );
  const states = stateSnapshot.iso === selectedIso ? stateSnapshot.values : {};
  const selectedState =
    selectedCatalogId === null ? null : (states[selectedCatalogId] ?? null);
  const trajectory =
    trajectorySnapshot &&
    trajectorySnapshot.iso === selectedIso &&
    trajectorySnapshot.catalogId === selectedCatalogId
      ? trajectorySnapshot.data
      : null;
  const trajectoryLoading =
    selectedIso !== "" &&
    selectedCatalogId !== null &&
    trajectory === null;
  const databaseUp = health?.status === "ok" && health.database === "up";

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
            onSelect={setSelectedCatalogId}
          />
        </aside>

        <section className="order-1 flex min-h-[52vh] flex-col lg:order-2 lg:min-h-0">
          <TimeControls
            selectedIso={selectedIso || "1970-01-01T00:00:00Z"}
            offsetMinutes={offsetMinutes}
            playing={playing}
            disabled={objects.length === 0}
            onOffsetChange={handleOffsetChange}
            onStep={handleStep}
            onTogglePlay={() => setPlaying((value) => !value)}
            onResetNow={handleResetNow}
          />
          <div className="relative min-h-0 flex-1">
            <OrbitalGlobe
              objects={objects}
              states={states}
              selectedCatalogId={selectedCatalogId}
              trajectory={trajectory}
              trajectoryLoading={trajectoryLoading}
              onSelectObject={setSelectedCatalogId}
            />
          </div>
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
