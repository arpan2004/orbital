import type { ObjectSummary, StateResponse, TrajectoryResponse } from "@/lib/api";
import { ageLabel, km, kmS, utcDateTime } from "@/lib/format";

interface StatePanelProps {
  object: ObjectSummary | null;
  state: StateResponse | null;
  trajectory: TrajectoryResponse | null;
  loading: boolean;
}

function Row({ label, value, tone }: { label: string; value: string; tone?: "warning" }) {
  return (
    <div className="flex items-baseline justify-between gap-3 border-b border-border/60 py-1.5">
      <dt className="font-mono text-[11px] uppercase tracking-wide text-secondary">{label}</dt>
      <dd
        className={`font-mono text-xs tabular-nums ${
          tone === "warning" ? "text-warning" : "text-foreground"
        }`}
      >
        {value}
      </dd>
    </div>
  );
}

export default function StatePanel({
  object,
  state,
  trajectory,
  loading,
}: StatePanelProps) {
  return (
    <div className="flex h-full min-h-0 flex-col overflow-y-auto">
      <div className="border-b border-border p-3">
        <p className="font-mono text-[11px] uppercase tracking-wider text-secondary">
          Object state
        </p>
        {object ? (
          <>
            <h2 className="mt-1 truncate text-base font-semibold">{object.name}</h2>
            <p className="font-mono text-xs text-secondary">
              NORAD #{object.catalog_id} · {object.source}
            </p>
          </>
        ) : (
          <p className="mt-1 font-mono text-xs text-secondary">Select an object</p>
        )}
      </div>

      {loading && !state && (
        <div className="space-y-2 p-3" aria-busy="true">
          {[0, 1, 2, 3, 4, 5].map((row) => (
            <div key={row} className="h-7 animate-pulse rounded-sm bg-muted" />
          ))}
        </div>
      )}

      {!loading && !state && (
        <p className="p-4 font-mono text-xs text-secondary">
          No propagated state available.
        </p>
      )}

      {state && (
        <div className="p-3">
          <dl>
            <Row label="Frame" value={state.frame.toUpperCase()} />
            <Row label="State time" value={utcDateTime(state.time_utc)} />
            <Row label="Element epoch" value={utcDateTime(state.element_epoch_utc)} />
            <Row
              label="Element age"
              value={ageLabel(state.element_age_seconds)}
              tone={state.element_age_seconds > 86_400 ? "warning" : undefined}
            />
            <Row label="Since epoch" value={`${state.minutes_since_epoch.toFixed(1)} min`} />
            <Row label="Source" value={state.source} />
          </dl>

          <div className="mt-4">
            <h3 className="mb-1 font-mono text-[11px] uppercase tracking-wider text-secondary">
              Position (ECEF km)
            </h3>
            <dl>
              <Row label="X" value={km(state.position_km[0])} />
              <Row label="Y" value={km(state.position_km[1])} />
              <Row label="Z" value={km(state.position_km[2])} />
            </dl>
          </div>

          <div className="mt-4">
            <h3 className="mb-1 font-mono text-[11px] uppercase tracking-wider text-secondary">
              Velocity (ECEF km/s)
            </h3>
            <dl>
              <Row label="VX" value={kmS(state.velocity_km_s[0])} />
              <Row label="VY" value={kmS(state.velocity_km_s[1])} />
              <Row label="VZ" value={kmS(state.velocity_km_s[2])} />
            </dl>
          </div>

          {trajectory && (
            <div className="mt-4 rounded-sm border border-border bg-surface p-2.5">
              <p className="font-mono text-[11px] uppercase tracking-wider text-secondary">
                Sampled trajectory
              </p>
              <p className="mt-1 font-mono text-xs tabular-nums">
                {trajectory.samples.length} samples · {trajectory.step_seconds}s step
              </p>
              <p className="mt-2 font-mono text-[11px] leading-relaxed text-secondary">
                SGP4 prediction from GP elements at the epoch above. Not an observation
                or a collision probability.
              </p>
            </div>
          )}
        </div>
      )}
    </div>
  );
}
