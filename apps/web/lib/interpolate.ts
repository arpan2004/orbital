// Linear interpolation over sampled SGP4 states for smooth playback between API samples.
// The samples themselves come from the Rust propagator; interpolation is display-only.

import type { StateResponse } from "@/lib/api";

export type Vec3 = [number, number, number];

export function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

export function lerpVec(a: Vec3, b: Vec3, t: number): Vec3 {
  return [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
}

export function distanceKm(a: Vec3, b: Vec3): number {
  const dx = a[0] - b[0];
  const dy = a[1] - b[1];
  const dz = a[2] - b[2];
  return Math.sqrt(dx * dx + dy * dy + dz * dz);
}

function bracket(samples: StateResponse[], timeMs: number): [number, number, number] {
  let lo = 0;
  let hi = samples.length - 1;
  while (hi - lo > 1) {
    const mid = Math.floor((lo + hi) / 2);
    if (Date.parse(samples[mid].time_utc) <= timeMs) lo = mid;
    else hi = mid;
  }
  const aMs = Date.parse(samples[lo].time_utc);
  const bMs = Date.parse(samples[hi].time_utc);
  const t = bMs > aMs ? Math.min(1, Math.max(0, (timeMs - aMs) / (bMs - aMs))) : 0;
  return [lo, hi, t];
}

export function sampleTrajectoryPosition(
  samples: StateResponse[],
  timeMs: number,
): Vec3 | null {
  if (samples.length === 0) return null;
  if (samples.length === 1) return samples[0].position_km;
  const first = Date.parse(samples[0].time_utc);
  const last = Date.parse(samples[samples.length - 1].time_utc);
  if (Number.isNaN(first) || Number.isNaN(last)) return null;
  if (timeMs <= first) return samples[0].position_km;
  if (timeMs >= last) return samples[samples.length - 1].position_km;
  const [lo, hi, t] = bracket(samples, timeMs);
  return lerpVec(samples[lo].position_km, samples[hi].position_km, t);
}

export function sampleTrajectoryState(
  samples: StateResponse[],
  timeMs: number,
): StateResponse | null {
  if (samples.length === 0) return null;
  if (samples.length === 1) return samples[0];
  const first = Date.parse(samples[0].time_utc);
  const last = Date.parse(samples[samples.length - 1].time_utc);
  if (Number.isNaN(first) || Number.isNaN(last)) return null;
  if (timeMs <= first) return samples[0];
  if (timeMs >= last) return samples[samples.length - 1];
  const [lo, hi, t] = bracket(samples, timeMs);
  const a = samples[lo];
  const b = samples[hi];
  const aMs = Date.parse(a.time_utc);
  return {
    ...a,
    time_utc: new Date(timeMs).toISOString(),
    position_km: lerpVec(a.position_km, b.position_km, t),
    velocity_km_s: lerpVec(a.velocity_km_s, b.velocity_km_s, t),
    element_age_seconds: a.element_age_seconds + (timeMs - aMs) / 1000,
    minutes_since_epoch: a.minutes_since_epoch + (timeMs - aMs) / 60_000,
  };
}
