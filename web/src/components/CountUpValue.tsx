import React, { useEffect, useRef, useState } from 'react';

interface CountUpValueProps {
  value: number;
  duration?: number;
  locale?: string;
}

/** Lightweight Count Up adaptation for live Worksy metrics; no animation package required. */
export const CountUpValue: React.FC<CountUpValueProps> = ({ value, duration = 650, locale = 'en-IN' }) => {
  const [displayValue, setDisplayValue] = useState(0);
  const lastDisplayedValue = useRef(0);

  useEffect(() => {
    const target = Number.isFinite(value) ? value : 0;
    const start = lastDisplayedValue.current;
    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;

    if (reduceMotion || start === target || duration <= 0) {
      lastDisplayedValue.current = target;
      setDisplayValue(target);
      return;
    }

    const startedAt = performance.now();
    let frame = 0;

    const tick = (now: number) => {
      const progress = Math.min(1, (now - startedAt) / duration);
      const eased = 1 - Math.pow(1 - progress, 3);
      const next = progress === 1 ? target : Math.round(start + (target - start) * eased);

      if (next !== lastDisplayedValue.current) {
        lastDisplayedValue.current = next;
        setDisplayValue(next);
      }

      if (progress < 1) frame = requestAnimationFrame(tick);
    };

    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [value, duration]);

  return <span aria-live="off">{displayValue.toLocaleString(locale)}</span>;
};
