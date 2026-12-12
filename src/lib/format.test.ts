import { describe, expect, it } from "vitest";

import {
  accuracyTone,
  evaluation,
  formatDuration,
  formatPercent,
  questionLabel,
  selectWeakWords,
  shortDateLabel,
  sliderProgress,
} from "./format";

describe("formatPercent", () => {
  it("rounds ratios to whole percents", () => {
    expect(formatPercent(0)).toBe("0%");
    expect(formatPercent(0.5)).toBe("50%");
    expect(formatPercent(0.876)).toBe("88%");
    expect(formatPercent(1)).toBe("100%");
  });

  it("clamps out-of-range and non-finite input", () => {
    expect(formatPercent(-1)).toBe("0%");
    expect(formatPercent(2)).toBe("100%");
    expect(formatPercent(Number.NaN)).toBe("—");
  });
});

describe("formatDuration", () => {
  it("formats mm:ss with zero padding", () => {
    expect(formatDuration(0)).toBe("00:00");
    expect(formatDuration(9_000)).toBe("00:09");
    expect(formatDuration(65_000)).toBe("01:05");
    expect(formatDuration(3_600_000)).toBe("60:00");
  });

  it("never returns negative durations", () => {
    expect(formatDuration(-500)).toBe("00:00");
  });
});

describe("evaluation", () => {
  it("uses neutral verdicts at the documented thresholds", () => {
    expect(evaluation(0.95)).toContain("继续保持");
    expect(evaluation(0.75)).toContain("错词");
    expect(evaluation(0.4)).toContain("重练");
  });
});

describe("accuracyTone", () => {
  it("maps accuracy to semantic tones", () => {
    expect(accuracyTone(0.8)).toBe("success");
    expect(accuracyTone(0.5)).toBe("warning");
    expect(accuracyTone(0.49)).toBe("danger");
  });
});

describe("sliderProgress", () => {
  it("computes clamped percentages", () => {
    expect(sliderProgress(60, 60, 260)).toBe("0%");
    expect(sliderProgress(160, 60, 260)).toBe("50%");
    expect(sliderProgress(260, 60, 260)).toBe("100%");
    expect(sliderProgress(300, 60, 260)).toBe("100%");
    expect(sliderProgress(1, 5, 5)).toBe("0%");
  });
});

describe("shortDateLabel", () => {
  it("labels today and formats other days", () => {
    expect(shortDateLabel("2026-12-11", true)).toBe("今天");
    expect(shortDateLabel("2026-12-05", false)).toBe("12-05");
  });
});

describe("selectWeakWords", () => {
  it("keeps practiced words under the threshold and respects the limit", () => {
    const words = [
      { rate: 0.9, total: 5 },
      { rate: 0.4, total: 5 },
      { rate: 0.0, total: 0 },
      { rate: 0.2, total: 3 },
    ];
    const weak = selectWeakWords(words);
    expect(weak).toHaveLength(2);
    expect(weak.map((word) => word.rate)).toEqual([0.4, 0.2]);
  });

  it("honours a custom limit", () => {
    const words = Array.from({ length: 30 }, () => ({ rate: 0.1, total: 1 }));
    expect(selectWeakWords(words, 0.6, 20)).toHaveLength(20);
  });
});

describe("questionLabel", () => {
  it("formats the 1-based progress label", () => {
    expect(questionLabel(3, 20)).toBe("第 3 / 20 题");
  });
});