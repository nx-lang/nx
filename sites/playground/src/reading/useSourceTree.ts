import { useEffect, useState } from "react";
import { languageService, MODEL_URI } from "../editor/NxEditor";
import { NO_ANSWERS, readingOf, readingRequest, type Answers, type Reading } from "./reading.ts";

export type { Reading } from "./reading.ts";

/**
 * The source tree of `source` while `active`, asked of the worker once typing pauses, as evaluation
 * is. The last tree stays shown, marked stale, until the next one arrives; nothing is asked while
 * the reading view is hidden. The tree of the text `immediate` holds is asked for at once, as after
 * an edit made in the reading itself. Another `document` starts with no tree, never the last one's.
 */
export function useSourceTree(
  source: string | null,
  active: boolean,
  document: number,
  debounceMs = 350,
  immediate?: { readonly current: string | null },
): Reading {
  const [held, setHeld] = useState<{ readonly document: number; readonly answers: Answers }>({
    document,
    answers: NO_ANSWERS,
  });
  const answers = held.document === document ? held.answers : NO_ANSWERS;

  useEffect(() => {
    if (!active || source === null || source === answers.text) {
      return;
    }
    const abort = new AbortController();
    // The first tree is asked for at once; later ones wait for typing to pause.
    const timer = setTimeout(
      () => {
        languageService
          .sourceTree(readingRequest(MODEL_URI, source), abort.signal)
          .then(
            (tree) => {
              if (!abort.signal.aborted) {
                setHeld({ document, answers: { tree, text: source, failure: null } });
              }
            },
            (error: unknown) => {
              if (!abort.signal.aborted) {
                const message = error instanceof Error ? error.message : String(error);
                setHeld((previous) => ({
                  document,
                  answers: {
                    ...(previous.document === document ? previous.answers : NO_ANSWERS),
                    failure: { source, message },
                  },
                }));
              }
            },
          );
      },
      answers.text === null || source === immediate?.current ? 0 : debounceMs,
    );
    return () => {
      abort.abort();
      clearTimeout(timer);
    };
    // `answers` is read only to skip work already done; a new answer must not ask again.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [source, active, document, debounceMs]);

  return readingOf(answers, source);
}
