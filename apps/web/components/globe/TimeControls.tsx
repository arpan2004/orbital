"use client";

import { utcDateTime } from "@/lib/format";
import { MAX_OFFSET_MINUTES, MIN_OFFSET_MINUTES } from "@/lib/time";

interface TimeControlsProps {
  selectedIso: string;
  offsetMinutes: number;
  playing: boolean;
  disabled: boolean;
  onOffsetChange: (minutes: number) => void;
  onStep: (deltaMinutes: number) => void;
  onTogglePlay: () => void;
  onResetNow: () => void;
}

function PlayIcon({ playing }: { playing: boolean }) {
  return playing ? (
    <svg viewBox="0 0 16 16" className="h-3.5 w-3.5" fill="currentColor" aria-hidden="true">
      <rect x="3" y="2.5" width="3.5" height="11" rx="0.5" />
      <rect x="9.5" y="2.5" width="3.5" height="11" rx="0.5" />
    </svg>
  ) : (
    <svg viewBox="0 0 16 16" className="h-3.5 w-3.5" fill="currentColor" aria-hidden="true">
      <path d="M4 2.5v11l9-5.5z" />
    </svg>
  );
}

export default function TimeControls({
  selectedIso,
  offsetMinutes,
  playing,
  disabled,
  onOffsetChange,
  onStep,
  onTogglePlay,
  onResetNow,
}: TimeControlsProps) {
  const buttonClass =
    "flex h-8 min-w-8 cursor-pointer items-center justify-center rounded-sm border border-border bg-background px-2 font-mono text-xs text-foreground transition-colors duration-150 hover:border-accent hover:text-accent disabled:cursor-not-allowed disabled:opacity-40";

  return (
    <div className="shrink-0 border-b border-border bg-surface px-3 py-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-baseline gap-3">
          <span className="font-mono text-[11px] uppercase tracking-wider text-secondary">
            Time (UTC)
          </span>
          <span className="font-mono text-sm tabular-nums text-foreground">
            {utcDateTime(selectedIso)}
          </span>
          <span className="font-mono text-[11px] tabular-nums text-accent">
            {offsetMinutes === 0 ? "NOW" : `${offsetMinutes > 0 ? "+" : ""}${offsetMinutes}m`}
          </span>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            className={buttonClass}
            disabled={disabled}
            onClick={() => onStep(-5)}
            aria-label="Step 5 minutes earlier"
          >
            −5m
          </button>
          <button
            type="button"
            className={`${buttonClass} w-9`}
            disabled={disabled}
            onClick={onTogglePlay}
            aria-label={playing ? "Pause time playback" : "Play time playback"}
            aria-pressed={playing}
          >
            <PlayIcon playing={playing} />
          </button>
          <button
            type="button"
            className={buttonClass}
            disabled={disabled}
            onClick={() => onStep(5)}
            aria-label="Step 5 minutes later"
          >
            +5m
          </button>
          <button
            type="button"
            className={buttonClass}
            disabled={disabled}
            onClick={onResetNow}
            aria-label="Reset to current time"
          >
            Now
          </button>
        </div>
      </div>

      <label htmlFor="time-offset" className="sr-only">
        Time offset from now in minutes
      </label>
      <input
        id="time-offset"
        type="range"
        min={MIN_OFFSET_MINUTES}
        max={MAX_OFFSET_MINUTES}
        step={1}
        value={offsetMinutes}
        disabled={disabled}
        onChange={(event) => {
          onOffsetChange(Number(event.target.value));
        }}
        className="mt-2 h-1.5 w-full cursor-pointer accent-accent disabled:cursor-not-allowed disabled:opacity-40"
      />
      <div className="flex justify-between font-mono text-[10px] text-secondary">
        <span>{MIN_OFFSET_MINUTES}m</span>
        <span>NOW</span>
        <span>+{MAX_OFFSET_MINUTES}m</span>
      </div>
    </div>
  );
}
