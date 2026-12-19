import type { Condition, Frequency, Schedule } from "@/types/schedules";

export const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

export const FREQUENCIES: { value: Frequency; label: string }[] = [
  { value: "hourly", label: "Every hour" },
  { value: "daily", label: "Every day" },
  { value: "weekly", label: "Every week" },
];

export const CONDITIONS: { value: Condition; label: string }[] = [
  { value: "always", label: "Always send the result" },
  { value: "rows", label: "Only when it returns rows" },
  { value: "no_rows", label: "Only when it returns no rows" },
  { value: "value_above", label: "Only when the first value is above…" },
  { value: "value_below", label: "Only when the first value is below…" },
];

const pad = (n: number) => String(n).padStart(2, "0");

/** "Every day at 09:30 UTC", "Every hour at :05", "Every Monday at 08:00 UTC". */
export function describeTiming(s: Pick<Schedule, "frequency" | "minute" | "hour" | "weekday">): string {
  switch (s.frequency) {
    case "hourly":
      return `Every hour at :${pad(s.minute)}`;
    case "daily":
      return `Every day at ${pad(s.hour)}:${pad(s.minute)} UTC`;
    case "weekly":
      return `Every ${WEEKDAYS[s.weekday] ?? "week"} at ${pad(s.hour)}:${pad(s.minute)} UTC`;
  }
}

export function describeCondition(condition: Condition, threshold: number | null): string {
  switch (condition) {
    case "always":
      return "Always sends";
    case "rows":
      return "Alerts when rows are returned";
    case "no_rows":
      return "Alerts when no rows are returned";
    case "value_above":
      return `Alerts when the first value is above ${threshold ?? "?"}`;
    case "value_below":
      return `Alerts when the first value is below ${threshold ?? "?"}`;
  }
}

export function needsThreshold(condition: Condition): boolean {
  return condition === "value_above" || condition === "value_below";
}

/** Client-side check of a destination URL (the server checks it again). */
export function destinationProblem(url: string): string | null {
  const value = url.trim();
  if (!value) return "Enter the URL to send results to.";
  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch {
    return "Enter a full URL, starting with https://";
  }
  if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return "Use an https:// URL.";
  if (parsed.username || parsed.password) return "Remove the user name and password from the URL.";
  return null;
}
