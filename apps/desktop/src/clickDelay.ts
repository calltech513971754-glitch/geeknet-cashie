import { useEffect, useRef } from "react";

/** A single click waits this long so a double-click (open the conversation) can cancel it. */
export const DOUBLE_CLICK_MS = 250;

/**
 * Run a row's single-click action a moment later, so that a double-click on the conversation name
 * opens the conversation instead of first opening details or folding the row.
 */
export function useSingleClick() {
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  return {
    later: (f: () => void) => { window.clearTimeout(timer.current); timer.current = window.setTimeout(f, DOUBLE_CLICK_MS); },
    cancel: () => window.clearTimeout(timer.current),
  };
}
