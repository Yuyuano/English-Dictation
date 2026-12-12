import { describe, expect, it } from "vitest";

import { firstIssueMessage, libraryNameSchema, wordsSchema } from "./schemas";

describe("libraryNameSchema", () => {
  it("accepts Chinese, Latin, digits, spaces, underscores and hyphens", () => {
    expect(libraryNameSchema.safeParse("CET4 核心词").success).toBe(true);
    expect(libraryNameSchema.safeParse("我的 词库-1").success).toBe(true);
    expect(libraryNameSchema.safeParse("  CET4  ").success).toBe(true);
  });

  it("rejects empty, over-long and path-like names", () => {
    expect(libraryNameSchema.safeParse("").success).toBe(false);
    expect(libraryNameSchema.safeParse("   ").success).toBe(false);
    expect(libraryNameSchema.safeParse("a/b").success).toBe(false);
    expect(libraryNameSchema.safeParse("a\\b").success).toBe(false);
    expect(libraryNameSchema.safeParse("a:b").success).toBe(false);
    expect(libraryNameSchema.safeParse("x".repeat(65)).success).toBe(false);
  });
});

describe("wordsSchema", () => {
  it("trims values and allows an empty meaning", () => {
    const result = wordsSchema.safeParse([{ word: "  apple ", meaning: "  苹果  " }]);
    expect(result.success).toBe(true);
    if (result.success) {
      expect(result.data[0]).toEqual({ word: "apple", meaning: "苹果" });
    }
  });

  it("rejects empty word lists", () => {
    expect(wordsSchema.safeParse([]).success).toBe(false);
  });

  it("rejects blank words", () => {
    expect(wordsSchema.safeParse([{ word: "   ", meaning: "x" }]).success).toBe(false);
  });

  it("rejects duplicate words case-insensitively", () => {
    const result = wordsSchema.safeParse([
      { word: "apple", meaning: "" },
      { word: "Apple", meaning: "" },
    ]);
    expect(result.success).toBe(false);
    expect(firstIssueMessage(result)).toContain("重复");
  });

  it("accepts phrases with internal punctuation", () => {
    const result = wordsSchema.safeParse([
      { word: "look forward to", meaning: "期待" },
      { word: "don't", meaning: "不要" },
    ]);
    expect(result.success).toBe(true);
  });
});