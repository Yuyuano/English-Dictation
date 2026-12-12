/** Turn an unknown IPC failure into a user-facing Chinese message. */
import { isBackendError } from "./types";

export function describeError(error: unknown): string {
  if (isBackendError(error)) return error.message;
  if (error instanceof Error) return error.message;
  if (typeof error === "string" && error.trim()) return error;
  return "发生未知错误，请重试";
}
