import { useRef, useState } from "react";

import type { Job } from "@/ipc/contract";
import { useAppStore } from "@/store/appStore";
import { ConfirmCard } from "@/ui/ConfirmCard";

export function FailedActions({ jobs }: { jobs: Job[] }) {
  const retry = useAppStore((store) => store.retry);
  const discard = useAppStore((store) => store.discard);
  const [confirming, setConfirming] = useState<string[] | null>(null);
  const skipButton = useRef<HTMLButtonElement>(null);
  const ids = jobs.map((job) => job.id);
  return (
    <div className="eyebrow-actions">
      <button ref={skipButton} type="button" className="eyebrow-btn" aria-expanded={confirming !== null} onClick={() => setConfirming(confirming ? null : ids)}>
        Skip all
      </button>
      <button type="button" className="eyebrow-btn" onClick={() => void retry(ids)}>
        Retry all
      </button>
      {confirming && (
        <ConfirmCard
          anchor={skipButton}
          label="Skip all failed sessions confirmation"
          message={`Skip what these ${confirming.length} sessions hold so far? If a source cannot be read, recording will stop for that session.`}
          action={`Skip ${confirming.length}`}
          onConfirm={() => void discard(confirming)}
          onClose={() => setConfirming(null)}
        />
      )}
    </div>
  );
}

export function JobActions({ job }: { job: Job }) {
  const retry = useAppStore((store) => store.retry);
  const discard = useAppStore((store) => store.discard);
  const [confirming, setConfirming] = useState(false);
  const discardButton = useRef<HTMLButtonElement>(null);
  return (
    <div className="row-actions">
      <button ref={discardButton} type="button" className="pill ghost" aria-expanded={confirming} onClick={() => setConfirming(!confirming)}>
        Skip
      </button>
      <button type="button" className="pill primary" onClick={() => void retry([job.id])}>
        Retry
      </button>
      {confirming && (
        <ConfirmCard
          anchor={discardButton}
          label="Skip failed session confirmation"
          message="Skip what this session holds so far? If the source cannot be read, recording will stop for this session."
          action="Skip"
          onConfirm={() => void discard([job.id])}
          onClose={() => setConfirming(false)}
        />
      )}
    </div>
  );
}
