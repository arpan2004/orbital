export function utcClock(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime())
    ? "--:--:--Z"
    : `${date.toISOString().slice(11, 19)}Z`;
}

export function utcDateTime(iso: string): string {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? "—" : date.toISOString().replace(".000Z", "Z");
}

export function km(value: number): string {
  return value.toFixed(1);
}

export function kmS(value: number): string {
  return value.toFixed(4);
}

export function ageLabel(seconds: number): string {
  const hours = Math.floor(seconds / 3600);
  if (hours >= 24) {
    return `${Math.floor(hours / 24)}d ${hours % 24}h`;
  }
  if (hours > 0) {
    return `${hours}h ${Math.floor((seconds % 3600) / 60)}m`;
  }
  return `${Math.floor(seconds / 60)}m`;
}
