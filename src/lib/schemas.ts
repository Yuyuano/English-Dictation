/** Zod schemas for every user-facing form (guardrail: validate before IPC). */
import { z } from "zod";

const NAME_MAX = 64;
const WORD_MAX = 120;
const MEANING_MAX = 240;

export const libraryNameSchema = z
  .string()
  .trim()
  .min(1, "词库名称不能为空")
  .max(NAME_MAX, `词库名称最多 ${NAME_MAX} 个字符`)
  .refine((value) => !value.startsWith(" "), "词库名称不能以空格开头")
  .refine(
    (value) => /^[\p{L}\p{N}_\- ]{1,64}$/u.test(value),
    "词库名称只能包含中文、英文、数字、空格、下划线和连字符",
  );

export const wordSchema = z.object({
  word: z.string().trim().min(1, "单词不能为空").max(WORD_MAX, `单词最多 ${WORD_MAX} 个字符`),
  meaning: z.string().trim().max(MEANING_MAX, `释义最多 ${MEANING_MAX} 个字符`).default(""),
});

export const wordsSchema = z
  .array(wordSchema)
  .min(1, "请至少录入一个单词")
  .superRefine((words, ctx) => {
    const seen = new Map<string, number>();
    words.forEach((word, index) => {
      const key = word.word.toLowerCase();
      const previous = seen.get(key);
      if (previous !== undefined) {
        ctx.addIssue({
          code: "custom",
          message: `存在重复单词「${word.word}」（第 ${previous + 1} 条与第 ${index + 1} 条）`,
        });
      } else {
        seen.set(key, index);
      }
    });
  });

export const apiWordSchema = z.object({
  word: z.string().trim().min(1),
  meaning: z.string().trim().max(MEANING_MAX).default(""),
});

export type LibraryNameInput = z.infer<typeof libraryNameSchema>;
export type WordInput = z.infer<typeof wordSchema>;

/** Collect the first error message from a Zod result. */
export function firstIssueMessage(result: z.ZodSafeParseResult<unknown>): string {
  if (result.success) return "";
  return result.error.issues[0]?.message ?? "输入有误";
}
