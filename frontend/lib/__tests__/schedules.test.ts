import { describe, expect, it } from "vitest";

import { describeCondition, describeTiming, destinationProblem, needsThreshold } from "@/lib/schedules";

describe("schedules", () => {
  it("describes timing in UTC", () => {
    expect(describeTiming({ frequency: "hourly", minute: 5, hour: 0, weekday: 0 })).toBe("Every hour at :05");
    expect(describeTiming({ frequency: "daily", minute: 30, hour: 9, weekday: 0 })).toBe("Every day at 09:30 UTC");
    expect(describeTiming({ frequency: "weekly", minute: 0, hour: 17, weekday: 4 })).toBe("Every Friday at 17:00 UTC");
  });

  it("describes conditions", () => {
    expect(describeCondition("always", null)).toBe("Always sends");
    expect(describeCondition("value_above", 100)).toBe("Alerts when the first value is above 100");
    expect(needsThreshold("value_below")).toBe(true);
    expect(needsThreshold("rows")).toBe(false);
  });

  it("checks destination URLs", () => {
    expect(destinationProblem("https://hooks.slack.com/services/T/B/X")).toBeNull();
    expect(destinationProblem("")).toMatch(/Enter the URL/);
    expect(destinationProblem("hooks.slack.com")).toMatch(/full URL/);
    expect(destinationProblem("ftp://example.com")).toMatch(/https/);
    expect(destinationProblem("https://u:p@example.com/x")).toMatch(/password/);
  });
});
