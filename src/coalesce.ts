/**
 * Lets `run` go one call at a time. A call made while it runs makes it run once more when it is done, however many
 * calls came, and every waiting caller gets what that last run gave. A screen that reloads on every state change
 * stays on the newest data: an older reply never lands after a newer one, and the last change is never skipped.
 */
export function coalesce<T>(run: () => Promise<T>): () => Promise<T> {
  let running: Promise<T> | null = null;
  let again = false;
  const loop = async (): Promise<T> => {
    try {
      for (;;) {
        again = false;
        try {
          const value = await run();
          if (!again) return value;
        } catch (error) {
          if (!again) throw error;
        }
      }
    } finally {
      running = null;
    }
  };
  return () => {
    if (running) {
      again = true;
      return running;
    }
    running = loop();
    return running;
  };
}
