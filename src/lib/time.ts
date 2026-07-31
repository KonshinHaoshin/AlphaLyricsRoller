export function formatTime(milliseconds: number): string {
  const safe = Math.max(0, Math.round(milliseconds));
  const hours = Math.floor(safe / 3_600_000);
  const minutes = Math.floor((safe % 3_600_000) / 60_000);
  const seconds = Math.floor((safe % 60_000) / 1_000);
  const ms = safe % 1_000;
  const hourPrefix = hours > 0 ? String(hours).padStart(2, "0") + ":" : "";
  return hourPrefix + String(minutes).padStart(2, "0") + ":" + String(seconds).padStart(2, "0") + "." + String(ms).padStart(3, "0");
}

export function parseTime(value: string): number | null {
  const input = value.trim().replace(",", ".");
  const values = input.split(":");
  if (values.length < 2 || values.length > 3) return null;
  const secondsAndMs = values.pop()!.split(".");
  const seconds = Number(secondsAndMs[0]);
  const milliseconds = Number((secondsAndMs[1] ?? "0").padEnd(3, "0").slice(0, 3));
  const minutes = Number(values.pop());
  const hours = values.length ? Number(values.pop()) : 0;
  if ([hours, minutes, seconds, milliseconds].some((number) => !Number.isFinite(number) || number < 0)) return null;
  return Math.round(hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + milliseconds);
}

