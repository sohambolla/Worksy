import React, { useEffect, useRef } from 'react';
import type { HTMLAttributes, ReactNode } from 'react';

interface MagnetProps extends Omit<HTMLAttributes<HTMLDivElement>, 'children'> {
  children: ReactNode;
  range?: number;
  maxOffset?: number;
}

/** Lightweight React Bits Magnet adaptation for small, decorative dashboard icons. */
export const Magnet: React.FC<MagnetProps> = ({ children, className = '', range = 128, maxOffset = 6, ...props }) => {
  const rootRef = useRef<HTMLDivElement>(null);
  const innerRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const root = rootRef.current;
    const inner = innerRef.current;
    if (!root || !inner) return;

    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    if (reduceMotion) return;

    const reset = () => { inner.style.transform = ''; };
    const onPointerMove = (event: PointerEvent) => {
      if (event.pointerType === 'touch') return;

      const rect = root.getBoundingClientRect();
      const dx = event.clientX - (rect.left + rect.width / 2);
      const dy = event.clientY - (rect.top + rect.height / 2);
      const outside = Math.hypot(
        Math.max(0, Math.abs(dx) - rect.width / 2),
        Math.max(0, Math.abs(dy) - rect.height / 2),
      );

      if (outside >= range) {
        reset();
        return;
      }

      const proximity = 1 - Math.pow(outside / Math.max(range, 1), 2) * (3 - 2 * outside / Math.max(range, 1));
      const x = Math.max(-maxOffset, Math.min(maxOffset, dx * 0.12 * proximity));
      const y = Math.max(-maxOffset, Math.min(maxOffset, dy * 0.12 * proximity));
      inner.style.transform = `translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0) scale(${(1 + proximity * 0.02).toFixed(3)})`;
    };

    window.addEventListener('pointermove', onPointerMove, { passive: true });
    window.addEventListener('blur', reset);
    document.documentElement.addEventListener('pointerleave', reset);

    return () => {
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('blur', reset);
      document.documentElement.removeEventListener('pointerleave', reset);
      reset();
    };
  }, [maxOffset, range]);

  return (
    <div {...props} ref={rootRef} className={`worksy-magnet ${className}`.trim()}>
      <div ref={innerRef} className="worksy-magnet__inner">{children}</div>
    </div>
  );
};
