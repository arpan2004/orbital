// Simulation scrub range and SGP4 trajectory pre-fetch window.
// The 6h future horizon matches the default screening window so any candidate
// close approach can be inspected directly on the globe.
export const MIN_OFFSET_MINUTES = -60;
export const MAX_OFFSET_MINUTES = 360;
export const TRAJECTORY_MINUTES = MAX_OFFSET_MINUTES - MIN_OFFSET_MINUTES;
