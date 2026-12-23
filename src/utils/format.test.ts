import { describe, expect, it } from "vitest";
import { formatBytes, formatDuration } from "./format";

describe("format utilities", () => {
  it("formats byte counts accurately", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MB");
  });

  it("formats durations cleanly", () => {
    expect(formatDuration(null)).toBe("—");
    expect(formatDuration(5)).toBe("0:05");
    expect(formatDuration(125)).toBe("2:05");
    expect(formatDuration(3665)).toBe("1:01:05");
  });
});
