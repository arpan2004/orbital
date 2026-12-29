"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ApiError,
  fetchConjunctions,
  fetchScreeningRuns,
  startScreening,
  type ConjunctionEventResponse,
  type ScreeningRunResponse,
} from "@/lib/api";
import { ageLabel, utcDateTime } from "@/lib/format";

interface ConjunctionDashboardProps {
  objectsReady: boolean;
  selectedEventId: number | null;
  onInspectEvent: (event: ConjunctionEventResponse) => void;
}

type SortBy = "separation" | "tca" | "velocity";

const SEPARATION_PRESETS = [
  { label: "All", value: "" },
  { label: "≤ 5 km", value: "5" },
  { label: "≤ 50 km", value: "50" },
  { label: "≤ 250 km", value: "250" },
  { label: "≤ 1000 km", value: "1000" },
];

function errorMessage(cause: unknown): string {
  if (cause instanceof ApiError) return `${cause.message}. Check the ORBITAL API on port 8080.`;
  return cause instanceof Error ? cause.message : "Unexpected request failure";
}

function elementAge(epochIso: string): string {
  const ageSeconds = (Date.now() - Date.parse(epochIso)) / 1000;
  return Number.isFinite(ageSeconds) ? ageLabel(Math.max(0, ageSeconds)) : "—";
}

export default function ConjunctionDashboard({
  objectsReady,
  selectedEventId,
  onInspectEvent,
}: ConjunctionDashboardProps) {
  const [runs, setRuns] = useState<ScreeningRunResponse[]>([]);
  const [activeRunId, setActiveRunId] = useState<number | null>(null);
  const [fetchedEvents, setFetchedEvents] = useState<ConjunctionEventResponse[]>([]);
  const [loading, setLoading] = useState(true);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState(true);
  const [hideShared, setHideShared] = useState(true);
  const [maxSeparation, setMaxSeparation] = useState("");
  const [sortBy, setSortBy] = useState<SortBy>("separation");
  const [query, setQuery] = useState("");
  const [thresholdKm, setThresholdKm] = useState("250");
  const [windowHours, setWindowHours] = useState("6");

  useEffect(() => {
    const controller = new AbortController();
    fetchScreeningRuns(10, controller.signal)
      .then((loaded) => {
        if (controller.signal.aborted) return;
        setRuns(loaded);
        const latestOk = loaded.find((run) => run.status === "ok");
        setActiveRunId(latestOk?.id ?? loaded[0]?.id ?? null);
        setLoading(false);
      })
      .catch((cause) => {
        if (controller.signal.aborted) return;
        setError(errorMessage(cause));
        setLoading(false);
      });
    return () => controller.abort();
  }, []);

  useEffect(() => {
    if (activeRunId === null) return;
    const controller = new AbortController();
    fetchConjunctions({ run_id: activeRunId, limit: 200 }, controller.signal)
      .then((loaded) => {
        if (!controller.signal.aborted) setFetchedEvents(loaded);
      })
      .catch((cause) => {
        if (!controller.signal.aborted) setError(errorMessage(cause));
      });
    return () => controller.abort();
  }, [activeRunId]);

  const events = useMemo(
    () => (activeRunId === null ? [] : fetchedEvents),
    [activeRunId, fetchedEvents],
  );

  const activeRun = useMemo(
    () => runs.find((run) => run.id === activeRunId) ?? null,
    [runs, activeRunId],
  );

  const handleRun = useCallback(async () => {
    const threshold = Number(thresholdKm);
    const hours = Number(windowHours);
    if (!Number.isFinite(threshold) || threshold <= 0 || threshold > 10_000) {
      setError("Screening threshold must be between 0 and 10 000 km.");
      return;
    }
    if (!Number.isFinite(hours) || hours <= 0 || hours > 24) {
      setError("Screening window must be between 0 and 24 hours.");
      return;
    }
    setRunning(true);
    setError(null);
    try {
      const start = new Date();
      const run = await startScreening({
        threshold_km: threshold,
        start_utc: start.toISOString(),
        end_utc: new Date(start.getTime() + hours * 3_600_000).toISOString(),
      });
      setRuns((previous) => [run, ...previous.filter((item) => item.id !== run.id)].slice(0, 10));
      setActiveRunId(run.id);
      setMaxSeparation("");
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setRunning(false);
    }
  }, [thresholdKm, windowHours]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    const limitKm = maxSeparation === "" ? null : Number(maxSeparation);
    const selected = events.filter((event) => {
      if (hideShared && event.shared_elements) return false;
      if (limitKm !== null && event.min_separation_km > limitKm) return false;
      if (!needle) return true;
      return (
        event.name_a.toLowerCase().includes(needle) ||
        event.name_b.toLowerCase().includes(needle) ||
        String(event.catalog_id_a).includes(needle) ||
        String(event.catalog_id_b).includes(needle)
      );
    });
    return selected.sort((a, b) => {
      if (sortBy === "separation") {
        return (
          a.min_separation_km - b.min_separation_km ||
          Date.parse(a.time_of_closest_approach) - Date.parse(b.time_of_closest_approach)
        );
      }
      if (sortBy === "velocity") {
        return (
          b.relative_velocity_km_s - a.relative_velocity_km_s ||
          a.min_separation_km - b.min_separation_km
        );
      }
      return (
        Date.parse(a.time_of_closest_approach) - Date.parse(b.time_of_closest_approach) ||
        a.min_separation_km - b.min_separation_km
      );
    });
  }, [events, hideShared, maxSeparation, query, sortBy]);

  const sharedCount = useMemo(
    () => events.filter((event) => event.shared_elements).length,
    [events],
  );
  const selectedEvent = useMemo(
    () => events.find((event) => event.id === selectedEventId) ?? null,
    [events, selectedEventId],
  );

  const controlClass =
    "h-8 cursor-pointer rounded-sm border border-border bg-background px-2 font-mono text-[11px] text-foreground transition-colors duration-150 hover:border-accent disabled:cursor-not-allowed disabled:opacity-40";

  return (
    <section
      aria-label="Candidate conjunction screening"
      className="flex min-h-0 shrink-0 flex-col border-t border-border bg-surface"
    >
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border px-3 py-2">
        <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
          <button
            type="button"
            onClick={() => setExpanded((value) => !value)}
            aria-expanded={expanded}
            className="inline-flex min-h-11 cursor-pointer items-center font-mono text-[11px] font-semibold uppercase tracking-wider text-foreground transition-colors duration-150 hover:text-accent sm:min-h-8"
          >
            {expanded ? "▾" : "▸"} Conjunction screening
          </button>
          <span className="font-mono text-[11px] tabular-nums text-secondary">
            {loading ? "loading…" : `${filtered.length} candidates`}
          </span>
          {sharedCount > 0 && (
            <button
              type="button"
              onClick={() => setHideShared((value) => !value)}
              aria-pressed={!hideShared}
              className="inline-flex min-h-11 cursor-pointer items-center rounded-sm border border-border px-2 font-mono text-[10px] text-secondary transition-colors duration-150 hover:border-accent hover:text-foreground sm:min-h-7 sm:py-0.5"
            >
              {hideShared ? `Show ${sharedCount} shared GP pairs` : `Hide ${sharedCount} shared GP pairs`}
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <label htmlFor="screening-threshold" className="sr-only">
            Screening threshold in km
          </label>
          <input
            id="screening-threshold"
            type="number"
            min={1}
            max={10000}
            step={10}
            value={thresholdKm}
            onChange={(event) => setThresholdKm(event.target.value)}
            className="h-8 w-20 rounded-sm border border-border bg-background px-2 font-mono text-[11px] tabular-nums text-foreground"
            aria-label="Screening threshold in km"
          />
          <label htmlFor="screening-hours" className="sr-only">
            Screening window in hours
          </label>
          <select
            id="screening-hours"
            value={windowHours}
            onChange={(event) => setWindowHours(event.target.value)}
            className={`${controlClass} w-16`}
            aria-label="Screening window in hours"
          >
            <option value="2">2h</option>
            <option value="6">6h</option>
            <option value="12">12h</option>
            <option value="24">24h</option>
          </select>
          <button
            type="button"
            onClick={handleRun}
            disabled={running || !objectsReady}
            className="h-8 cursor-pointer rounded-sm border border-accent bg-accent/15 px-2.5 font-mono text-[11px] font-medium text-foreground transition-colors duration-150 hover:bg-accent/25 disabled:cursor-not-allowed disabled:opacity-40"
          >
            {running ? "Screening…" : "Run screening"}
          </button>
          <button
            type="button"
            onClick={() => setExpanded((value) => !value)}
            className={`${controlClass} hidden sm:inline-flex`}
            aria-label={expanded ? "Collapse conjunction panel" : "Expand conjunction panel"}
          >
            {expanded ? "Hide" : "Show"}
          </button>
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 border-b border-destructive/40 bg-destructive/10 px-3 py-1.5 font-mono text-[11px] text-destructive"
        >
          <span className="min-w-0 truncate">{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="cursor-pointer px-1 hover:underline"
          >
            Dismiss
          </button>
        </div>
      )}

      {expanded && (
        <div className="flex min-h-0 flex-col lg:h-[240px]">
          <div className="flex flex-wrap items-center gap-2 border-b border-border/60 px-3 py-2">
            <label htmlFor="conjunction-query" className="sr-only">
              Filter candidates by object name or catalog ID
            </label>
            <input
              id="conjunction-query"
              type="search"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Filter object or NORAD ID"
              className="h-8 min-w-0 flex-1 rounded-sm border border-border bg-background px-2 font-mono text-[11px] text-foreground placeholder:text-secondary/70 sm:max-w-[220px]"
            />
            <label htmlFor="conjunction-separation" className="sr-only">
              Maximum separation filter
            </label>
            <select
              id="conjunction-separation"
              value={maxSeparation}
              onChange={(event) => setMaxSeparation(event.target.value)}
              className={`${controlClass} max-w-[110px]`}
            >
              {SEPARATION_PRESETS.map((preset) => (
                <option key={preset.value} value={preset.value}>
                  {preset.label}
                </option>
              ))}
            </select>
            <label htmlFor="conjunction-sort" className="sr-only">
              Rank candidates by
            </label>
            <select
              id="conjunction-sort"
              value={sortBy}
              onChange={(event) => setSortBy(event.target.value as SortBy)}
              className={`${controlClass} max-w-[150px]`}
            >
              <option value="separation">Rank: closest first</option>
              <option value="tca">Rank: earliest TCA</option>
              <option value="velocity">Rank: highest Δv</option>
            </select>
            {runs.length > 0 && (
              <>
                <label htmlFor="screening-run" className="sr-only">
                  Screening run
                </label>
                <select
                  id="screening-run"
                  value={activeRunId ?? ""}
                  onChange={(event) => setActiveRunId(Number(event.target.value))}
                  className={`${controlClass} max-w-[120px]`}
                >
                  {runs.map((run) => (
                    <option key={run.id} value={run.id}>
                      Run #{run.id} · {run.threshold_km} km
                    </option>
                  ))}
                </select>
              </>
            )}
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto">
            {loading && (
              <div className="space-y-2 p-3" aria-busy="true">
                {[0, 1, 2, 3].map((row) => (
                  <div key={row} className="h-10 animate-pulse rounded-sm bg-muted" />
                ))}
              </div>
            )}

            {!loading && activeRun === null && (
              <p className="p-4 font-mono text-xs text-secondary">
                No screening runs yet. Set a threshold and select Run screening to evaluate the
                catalog.
              </p>
            )}

            {!loading && activeRun !== null && filtered.length === 0 && (
              <p className="p-4 font-mono text-xs text-secondary">
                No candidate close approaches match these filters for run #{activeRun.id}.
              </p>
            )}

            <ul aria-label="Candidate close approaches" className="divide-y divide-border/60">
              {filtered.map((event, index) => {
                const isSelected = event.id === selectedEventId;
                const close = !event.shared_elements && event.min_separation_km <= 25;
                return (
                  <li key={event.id}>
                    <button
                      type="button"
                      onClick={() => onInspectEvent(event)}
                      aria-pressed={isSelected}
                      className={`flex w-full cursor-pointer flex-col gap-1 border-l-2 px-3 py-2 text-left transition-colors duration-150 sm:grid sm:grid-cols-[minmax(0,1fr)_96px_180px_92px] sm:items-center sm:gap-3 ${
                        isSelected
                          ? "border-l-accent bg-muted/60"
                          : "border-l-transparent hover:bg-muted/40"
                      }`}
                    >
                      <span className="flex min-w-0 items-baseline gap-2">
                        <span className="w-6 shrink-0 font-mono text-[10px] tabular-nums text-secondary">
                          {String(index + 1).padStart(2, "0")}
                        </span>
                        <span className="min-w-0 truncate text-xs text-foreground">
                          {event.name_a}
                          <span className="font-mono text-[11px] text-secondary">
                            {" "}
                            #{event.catalog_id_a}
                          </span>
                          <span className="mx-1.5 font-mono text-[11px] text-secondary">↔</span>
                          {event.name_b}
                          <span className="font-mono text-[11px] text-secondary">
                            {" "}
                            #{event.catalog_id_b}
                          </span>
                        </span>
                      </span>
                      <span
                        className={`font-mono text-xs tabular-nums ${
                          event.shared_elements
                            ? "text-secondary"
                            : close
                              ? "text-warning"
                              : "text-foreground"
                        }`}
                      >
                        {event.min_separation_km.toFixed(1)} km
                        {event.shared_elements && (
                          <span className="ml-1 text-[10px] text-secondary">shared</span>
                        )}
                      </span>
                      <span className="font-mono text-[11px] tabular-nums text-secondary">
                        {utcDateTime(event.time_of_closest_approach)}
                      </span>
                      <span className="font-mono text-[11px] tabular-nums text-foreground">
                        {event.relative_velocity_km_s.toFixed(3)} km/s
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>

          {selectedEvent && (
            <div className="shrink-0 border-t border-accent/40 bg-background/70 px-3 py-2">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-mono text-[11px] uppercase tracking-wider text-accent">
                  Selected candidate · TCA {utcDateTime(selectedEvent.time_of_closest_approach)}
                </span>
                <span className="font-mono text-[10px] text-secondary">
                  Run #{selectedEvent.screening_run_id} · {selectedEvent.algorithm_version}
                </span>
              </div>
              <div className="mt-1.5 grid grid-cols-2 gap-x-4 gap-y-1 font-mono text-[11px] sm:grid-cols-4">
                <span className="text-secondary">
                  Min sep <span className="text-foreground">{selectedEvent.min_separation_km.toFixed(1)} km</span>
                </span>
                <span className="text-secondary">
                  Threshold <span className="text-foreground">{selectedEvent.threshold_km} km</span>
                </span>
                <span className="text-secondary">
                  Δv <span className="text-foreground">{selectedEvent.relative_velocity_km_s.toFixed(3)} km/s</span>
                </span>
                <span className="text-secondary">
                  Epochs{" "}
                  <span className="text-foreground">
                    {elementAge(selectedEvent.element_epoch_a)} / {elementAge(selectedEvent.element_epoch_b)}
                  </span>
                </span>
                <span className="col-span-2 truncate text-secondary">
                  Epoch A <span className="text-foreground">{utcDateTime(selectedEvent.element_epoch_a)}</span>
                </span>
                <span className="col-span-2 truncate text-secondary">
                  Epoch B <span className="text-foreground">{utcDateTime(selectedEvent.element_epoch_b)}</span>
                </span>
              </div>
              <p className="mt-1.5 font-mono text-[10px] leading-relaxed text-secondary">
                SGP4 candidate close approach in TEME from CelesTrak GP elements. Not an observation
                and not a collision probability.
                {selectedEvent.shared_elements
                  ? " Both objects share one GP element set (e.g. docked spacecraft)."
                  : ""}
              </p>
            </div>
          )}

          {activeRun && (
            <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 border-t border-border/60 px-3 py-1.5 font-mono text-[10px] text-secondary">
              <span>
                Run #{activeRun.id} · {activeRun.status.toUpperCase()} · {activeRun.frame.toUpperCase()}
              </span>
              <span>
                {activeRun.objects_screened} objects / {activeRun.pairs_evaluated} pairs
              </span>
              <span>{activeRun.algorithm_version}</span>
              <span>
                step {activeRun.step_seconds}s · threshold {activeRun.threshold_km} km
              </span>
              {activeRun.duration_ms !== null && <span>{activeRun.duration_ms} ms</span>}
              {activeRun.events_truncated && (
                <span className="text-warning">event list truncated</span>
              )}
            </div>
          )}
        </div>
      )}
    </section>
  );
}
